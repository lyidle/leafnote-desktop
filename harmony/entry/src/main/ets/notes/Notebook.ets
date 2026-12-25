import { fileIo as fs } from '@kit.CoreFileKit'
import { request } from '../common/Core'
import { atomicWrite, read, readDocument } from '../common/Files'
import { ALL, commit, Deletion, LibraryIndex, loadIndex, Note, NoteGroup, NoteOrder, uuid, validId } from './LibraryIndex'

export const NOTE_LIMIT: number = 2 * 1024 * 1024

export class Notebook {
  private root: string
  private index: string

  constructor(dir: string) {
    this.root = dir
    this.index = dir + '/notes.json'
  }

  private path(id: string, alternate: boolean): string {
    if (!validId(id)) {
      throw new Error('无效笔记')
    }
    return this.root + '/' + id + (alternate ? '.alt.md' : '.md')
  }

  private newId(catalog: LibraryIndex): string {
    const id = uuid()
    if (catalog.notes.some((row: Note) => row.id === id) ||
      catalog.deletions.some((event: Deletion) => event.targetId === id) ||
      fs.accessSync(this.path(id, false)) || fs.accessSync(this.path(id, true))) {
      throw new Error('笔记标识冲突')
    }
    return id
  }

  private cleaning: boolean = false
  private queued: boolean = false

  catalog(): LibraryIndex {
    const catalog = loadIndex(this.index)
    this.scheduleCleanup(catalog)
    return catalog
  }

  private scheduleCleanup(catalog: LibraryIndex): void {
    if (this.cleaning) {
      this.queued = this.queued || catalog.pendingPurges.length > 0
    } else if (catalog.pendingPurges.length > 0) {
      this.cleaning = true
      this.cleanup(catalog).finally(() => {
        this.cleaning = false
        if (this.queued) {
          this.queued = false
          try {
            this.catalog()
          } catch (e) {
            // A later read retries from the durable queue.
          }
        }
      })
    }
  }

  // Remove files only after their deletion records are durable. Failed work stays queued.
  private async cleanup(snapshot: LibraryIndex): Promise<void> {
    const live = new Set<string>(snapshot.notes.map((note: Note) => note.id.toLowerCase()))
    const removed = new Set<string>()
    for (const event of snapshot.deletions) {
      if (event.kind === 'note') {
        removed.add(event.targetId)
      }
    }
    const completed = new Set<string>()
    for (const id of snapshot.pendingPurges) {
      if (!validId(id) || live.has(id.toLowerCase()) || !removed.has(id)) {
        continue
      }
      try {
        for (const alternate of [false, true]) {
          const path = this.path(id, alternate)
          if (fs.accessSync(path)) {
            await fs.unlink(path)
          }
        }
        completed.add(id)
      } catch (e) {
        continue
      }
    }
    if (!completed.size) {
      return
    }
    try {
      // Other edits may have committed during the asynchronous file operations.
      const latest = loadIndex(this.index)
      latest.pendingPurges = latest.pendingPurges.filter((id: string) => !completed.has(id))
      commit(this.index, latest)
    } catch (e) {
      return
    }
  }

  async list(catalog: LibraryIndex, query: string, scope: string, order: NoteOrder,
    cancelled: () => boolean): Promise<Note[]> {
    const key = query.trim().toLowerCase()
    const results: Note[] = []
    for (const row of catalog.notes) {
      if (cancelled()) {
        return []
      }
      if (scope !== ALL && row.groupId !== scope) {
        continue
      }
      if (key && !row.title.toLowerCase().includes(key) && !row.excerpt.toLowerCase().includes(key)) {
        const text = await readDocument(this.path(row.id, row.alternate), NOTE_LIMIT)
        if (!text.toLowerCase().includes(key)) {
          continue
        }
      }
      results.push(row)
    }
    return results.sort((left: Note, right: Note) => {
      if (left.pinned !== right.pinned) {
        return left.pinned ? -1 : 1
      }
      const title = order === NoteOrder.Title ? left.title.localeCompare(right.title) : 0
      const date = order === NoteOrder.Oldest ? left.modifiedAt - right.modifiedAt : right.modifiedAt - left.modifiedAt
      return title || date || left.id.localeCompare(right.id)
    })
  }

  body(id: string): string {
    const note = loadIndex(this.index).notes.find((row: Note) => row.id === id)
    if (!note) {
      throw new Error('找不到笔记')
    }
    return read(this.path(id, note.alternate), NOTE_LIMIT)
  }

  save(id: string, raw: string, groupId: string = ''): string {
    if (request('valid', raw) !== '1') {
      throw new Error('笔记不能超过 2 MiB')
    }
    const catalog = loadIndex(this.index)
    let note = catalog.notes.find((row: Note) => row.id === id)
    if (!note) {
      if (id || (groupId && !catalog.groups.some((group: NoteGroup) => group.id === groupId))) {
        throw new Error('找不到笔记或分组')
      }
      note = new Note()
      note.id = this.newId(catalog)
      note.groupId = groupId
      catalog.notes.push(note)
    }
    const clean = request('open', raw).trimStart()
    note.title = request('title', clean)
    const firstBreak = clean.indexOf('\n')
    note.excerpt = firstBreak < 0 ? '' : clean.slice(firstBreak + 1, firstBreak + 130).replace(/\s+/g, ' ').trim()
    note.modifiedAt = Math.max(Date.now(), note.modifiedAt + 1)
    // Publish the next body via one atomic index swap. Never overwrite the committed slot.
    const previous = this.path(note.id, note.alternate)
    note.alternate = id !== '' && !note.alternate
    const path = this.path(note.id, note.alternate)
    atomicWrite(path, raw)
    try {
      commit(this.index, catalog)
    } catch (e) {
      fs.unlinkSync(path)
      throw new Error('索引保存失败')
    }
    if (id) {
      try {
        fs.unlinkSync(previous)
      } catch (e) {
        // The write already committed. The unused slot is replaced on the next edit.
      }
    }
    return note.id
  }

  duplicate(id: string): void {
    const catalog = loadIndex(this.index)
    const source = catalog.notes.find((row: Note) => row.id === id)
    if (!source) {
      throw new Error('无法复制笔记')
    }
    const copy = new Note()
    copy.id = this.newId(catalog)
    copy.modifiedAt = Date.now()
    copy.title = source.title
    copy.excerpt = source.excerpt
    copy.groupId = source.groupId
    const path = this.path(copy.id, false)
    try {
      fs.copyFileSync(this.path(source.id, source.alternate), path)
      catalog.notes.push(copy)
      commit(this.index, catalog)
    } catch (e) {
      if (fs.accessSync(path)) {
        fs.unlinkSync(path)
      }
      throw new Error('无法创建副本')
    }
  }

  update(ids: string[], operation: string, groupId: string = ''): void {
    const catalog = loadIndex(this.index)
    const selected = new Set<string>(ids)
    const targets = catalog.notes.filter((note: Note) => selected.has(note.id))
    if (!ids.length || selected.size !== ids.length || targets.length !== ids.length ||
      new Set<string>(targets.map((row: Note) => row.id)).size !== selected.size) {
      throw new Error('笔记状态已变化')
    }
    if (operation === 'move' && groupId && !catalog.groups.some((group: NoteGroup) => group.id === groupId)) {
      throw new Error('找不到分组')
    }
    const now = Date.now()
    for (const target of targets) {
      if (operation === 'pin') {
        target.pinned = !target.pinned
      } else if (operation === 'move') {
        if (target.groupId === groupId) {
          continue
        }
        target.groupId = groupId
      } else if (operation === 'delete') {
        catalog.deletions.push(new Deletion('note', target.id, target.modifiedAt))
        catalog.pendingPurges.push(target.id)
        continue
      } else {
        throw new Error('操作无效')
      }
      target.modifiedAt = Math.max(now, target.modifiedAt + 1)
    }
    if (operation === 'delete') {
      catalog.notes = catalog.notes.filter((note: Note) => !selected.has(note.id))
    }
    commit(this.index, catalog)
    if (operation === 'delete') {
      this.scheduleCleanup(catalog)
    }
  }

  saveGroup(id: string, name: string): string {
    const catalog = loadIndex(this.index)
    const value = name.trim()
    const stem = value.split('.')[0].trimEnd().toUpperCase()
    if (!value || value.length > 64 || value.endsWith('.') || /[\x00-\x1f\x7f-\x9f\\/:*?"<>|]/.test(value) ||
      /^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|COM[1-9¹²³]|LPT[1-9¹²³])$/.test(stem) ||
      ['全部笔记', '未分类'].includes(value) || catalog.groups.some((other: NoteGroup) =>
      other.id !== id && other.name.toLowerCase() === value.toLowerCase())) {
      throw new Error('请输入 1 到 64 个字符，避免重名、保留名称和文件名禁用符号')
    }
    const target = id ? catalog.groups.find((group: NoteGroup) => group.id === id) : new NoteGroup()
    if (!target) {
      throw new Error('找不到分组')
    }
    if (!id) {
      catalog.groups.push(target)
    }
    target.name = value
    target.modifiedAt = Math.max(Date.now(), target.modifiedAt + 1)
    commit(this.index, catalog)
    return target.id
  }

  removeGroup(id: string): void {
    const catalog = loadIndex(this.index)
    const pos = catalog.groups.findIndex((group: NoteGroup) => group.id === id)
    if (pos < 0) {
      throw new Error('找不到分组')
    }
    catalog.deletions.push(new Deletion('group', id, catalog.groups[pos].modifiedAt))
    catalog.groups.splice(pos, 1)
    for (const note of catalog.notes) {
      if (note.groupId === id) {
        note.groupId = ''
        note.modifiedAt = Math.max(Date.now(), note.modifiedAt + 1)
      }
    }
    commit(this.index, catalog)
  }
}
