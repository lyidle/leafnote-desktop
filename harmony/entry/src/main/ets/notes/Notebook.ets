import { fileIo as fs } from '@kit.CoreFileKit'
import { util } from '@kit.ArkTS'
import { request } from '../common/Core'
import { atomicWrite, read, readOptional } from '../common/Files'

export const NOTE_LIMIT: number = 2 * 1024 * 1024

export class Note {
  id: string = ''
  title: string = ''
  excerpt: string = ''
  pinned: boolean = false
  trash: boolean = false
  modified: number = 0
}

export class Notebook {
  private root: string
  private index: string

  constructor(dir: string) {
    this.root = dir
    this.index = this.root + '/notes.json'
  }

  private path(id: string): string {
    if (!/^[0-9a-fA-F-]{36}$/.test(id)) {
      throw new Error('无效笔记')
    }
    return this.root + '/' + id + '.md'
  }

  private all(): Note[] {
    const raw = readOptional(this.index, 16 * 1024 * 1024)
    return raw ? JSON.parse(raw) as Note[] : []
  }

  list(query: string, trash: boolean): Note[] {
    const key = query.trim().toLowerCase()
    return this.all().filter((row: Note) => row.trash === trash &&
      (!key || row.title.toLowerCase().includes(key) || row.excerpt.toLowerCase().includes(key)))
      .sort((left: Note, right: Note) => left.pinned === right.pinned ?
        right.modified - left.modified : left.pinned ? -1 : 1)
  }

  body(id: string): string {
    return read(this.path(id), NOTE_LIMIT)
  }

  save(id: string, raw: string): string {
    if (request('valid', raw) !== '1') {
      throw new Error('笔记不能超过 2 MiB')
    }
    const notes = this.all()
    let note = notes.find((row: Note) => row.id === id)
    if (!note) {
      if (id) {
        throw new Error('找不到笔记')
      }
      note = new Note()
      note.id = util.generateRandomUUID(true)
      notes.push(note)
    }
    const clean = request('open', raw)
    note.title = request('title', clean)
    const firstBreak = clean.indexOf('\n')
    note.excerpt = firstBreak < 0 ? '' : clean.slice(firstBreak + 1, firstBreak + 130).replace(/\s+/g, ' ').trim()
    note.modified = Date.now()
    const path = this.path(note.id)
    const index = JSON.stringify(notes)
    if (new util.TextEncoder().encodeInto(index).byteLength > 16 * 1024 * 1024) {
      throw new Error('笔记索引已满')
    }
    atomicWrite(path, raw)
    try {
      atomicWrite(this.index, index)
    } catch (e) {
      if (id === '') {
        fs.unlinkSync(path)
      }
      throw new Error('索引保存失败')
    }
    return note.id
  }

  update(id: string, operation: string): void {
    const notes = this.all()
    const pos = notes.findIndex((row: Note) => row.id === id)
    if (pos < 0) {
      return
    }
    const target = notes[pos]
    if (operation === 'pin') {
      target.pinned = !target.pinned
    } else if (operation === 'trash') {
      target.trash = !target.trash
    } else if (operation === 'delete' && target.trash) {
      const path = this.path(id)
      notes.splice(pos, 1)
      atomicWrite(this.index, JSON.stringify(notes))
      fs.unlinkSync(path)
      return
    }
    atomicWrite(this.index, JSON.stringify(notes))
  }
}
