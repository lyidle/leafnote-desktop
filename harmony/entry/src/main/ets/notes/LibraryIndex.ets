import { util } from '@kit.ArkTS'
import { fileIo as fs } from '@kit.CoreFileKit'
import { atomicWrite, read } from '../common/Files'

const LIMIT: number = 16 * 1024 * 1024

export function uuid(): string {
  return util.generateRandomUUID(true).toLowerCase()
}

export class Note {
  id: string = ''
  title: string = ''
  excerpt: string = ''
  pinned: boolean = false
  modifiedAt: number = 0
  groupId: string = ''
  alternate: boolean = false
}

export class NoteGroup {
  id: string = uuid()
  name: string = ''
  modifiedAt: number = Date.now()
}

export class Deletion {
  id: string = uuid()
  kind: string
  targetId: string
  modifiedAt: number

  constructor(kind: string, targetId: string, previous: number) {
    this.kind = kind
    this.targetId = targetId
    this.modifiedAt = Math.max(Date.now(), previous + 1)
  }
}

export class LibraryIndex {
  notes: Note[] = []
  groups: NoteGroup[] = []
  deletions: Deletion[] = []
  pendingPurges: string[] = []
}

export function commit(path: string, catalog: LibraryIndex): void {
  const data = JSON.stringify(catalog)
  if (new util.TextEncoder().encodeInto(data).byteLength > LIMIT) {
    throw new Error('笔记索引已满')
  }
  atomicWrite(path, data)
}

export function loadIndex(path: string): LibraryIndex {
  if (!fs.accessSync(path)) {
    return new LibraryIndex()
  }
  const data = read(path, LIMIT)
  if (data.trimStart().startsWith('[')) {
    return upgrade(path, JSON.parse(data) as PreviousNote[])
  }
  const catalog = JSON.parse(data) as LibraryIndex
  if (!Array.isArray(catalog.notes) || !Array.isArray(catalog.groups) ||
    !Array.isArray(catalog.deletions) || !Array.isArray(catalog.pendingPurges)) {
    throw new Error('笔记索引无效')
  }
  return catalog
}

class PreviousNote {
  id: string = ''
  title: string = ''
  excerpt: string = ''
  pinned: boolean = false
  modified: number = 0
  trash: boolean = false
}

// Convert the flat desktop index in place. Its UUID still resolves to the same Markdown file.
function upgrade(path: string, previous: PreviousNote[]): LibraryIndex {
  const catalog = new LibraryIndex()
  const seen = new Set<string>()
  for (const old of previous) {
    if (typeof old.trash !== 'boolean' || !validId(old.id) || seen.has(old.id.toLowerCase()) || !Number.isFinite(old.modified)) {
      throw new Error('笔记索引无效')
    }
    seen.add(old.id.toLowerCase())
    if (old.trash) {
      catalog.deletions.push(new Deletion('note', old.id, old.modified))
      catalog.pendingPurges.push(old.id)
      continue
    }
    const note = new Note()
    note.id = old.id
    note.title = old.title
    note.excerpt = old.excerpt
    note.pinned = old.pinned
    note.modifiedAt = old.modified
    catalog.notes.push(note)
  }
  commit(path, catalog)
  return catalog
}

export function validId(id: string): boolean {
  return typeof id === 'string' && /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id)
}

export enum NoteOrder {
  Latest,
  Title,
  Oldest
}

export const ALL = 'all'

export class Category {
  id: string
  name: string
  count: number = 0

  constructor(id: string, name: string) {
    this.id = id
    this.name = name
  }
}

export function categories(catalog: LibraryIndex): Category[] {
  const all = new Category(ALL, '全部笔记')
  const unfiled = new Category('', '未分类')
  const rows: Category[] = [all, unfiled]
  const byId = new Map<string, Category>()
  for (const group of catalog.groups) {
    const row = new Category(group.id, group.name)
    rows.push(row)
    byId.set(group.id, row)
  }
  for (const note of catalog.notes) {
    all.count++
    const row = byId.get(note.groupId) ?? unfiled
    row.count++
  }
  return rows
}
