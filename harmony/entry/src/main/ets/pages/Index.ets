import { common } from '@kit.AbilityKit'
import { Rows } from '../common/Rows'
import { EmptyState } from '../common/Controls'
import { chooseDocuments, readDocument } from '../common/Files'
import { interfaceStore, saveOption } from '../common/Preferences'
import { ShelfToolbar } from '../notes/ShelfToolbar'
import { ALL, categories, Category, Note, NoteOrder } from '../notes/LibraryIndex'
import { Notebook, NOTE_LIMIT } from '../notes/Notebook'
import { SelectionBar } from '../notes/SelectionBar'
import { NoteCard } from '../notes/NoteCard'
import { GroupPanel } from '../notes/GroupPanel'

@Entry
@Component
struct Index {
  @StorageProp('reduceMotion') reduce: boolean = false
  private context = this.getUIContext().getHostContext() as common.UIAbilityContext
  private library = new Notebook(this.context.filesDir)
  private rows = new Rows<Note>()
  @State count: number = 0
  @State query: string = ''
  @State scope: string = ALL
  @State heading: string = '全部笔记'
  @State items: Category[] = []
  @State panel: boolean = false
  @State moving: boolean = false
  private moveTargets: string[] = []
  @State selecting: boolean = false
  @State selected: Set<string> = new Set<string>()
  @State current: string = ALL
  @State cards: boolean = false
  @State wide: boolean = false
  @State columns: number = 2
  @State order: NoteOrder = NoteOrder.Latest
  @State searching: boolean = false
  @State importing: boolean = false
  private pending: number = -1
  private revision: number = 0

  aboutToAppear(): void {
    const prefs = interfaceStore(this.context)
    this.cards = prefs.getSync('cards', false) as boolean
    this.order = prefs.getSync('order', NoteOrder.Latest) as NoteOrder
  }

  onPageShow(): void {
    const template = AppStorage.get<string>('pluginResult')
    if (template) {
      AppStorage.delete('pluginResult')
      this.create(template)
    }
    this.refresh()
  }

  onPageHide(): void {
    this.cancelSearch()
  }

  onBackPress(): boolean {
    if (this.panel) {
      this.panel = false
      return true
    }
    if (this.selecting) {
      this.endSelection()
      return true
    }
    if (this.query) {
      this.query = ''
      this.refresh()
      return true
    }
    if (this.scope !== ALL) {
      this.select(ALL)
      return true
    }
    return false
  }

  private cancelSearch(): void {
    clearTimeout(this.pending)
    this.revision++
  }

  private toast(message: string): void {
    this.getUIContext().getPromptAction().showToast({ message: message })
  }

  private async refresh(): Promise<void> {
    this.cancelSearch()
    this.endSelection()
    const revision = this.revision
    try {
      const catalog = this.library.catalog()
      this.items = categories(catalog)
      this.heading = this.items.find((item: Category) => item.id === this.scope)?.name ?? '全部笔记'
      this.searching = this.query.trim().length > 0
      const results = await this.library.list(catalog, this.query, this.scope, this.order,
        () => revision !== this.revision)
      if (revision === this.revision) {
        this.rows.replace(results)
        this.count = results.length
      }
    } catch (e) {
      if (revision === this.revision) {
        this.rows.replace([])
        this.count = 0
        this.toast('笔记读取失败')
      }
    } finally {
      if (revision === this.revision) {
        this.searching = false
      }
    }
  }

  private create(text: string): void {
    try {
      const groupId = this.scope === ALL ? '' : this.scope
      const id = this.library.save('', text, groupId)
      this.query = ''
      this.open(id)
    } catch (e) {
      this.toast('无法保存，请检查空间和文件大小')
    }
  }

  private async importNote(): Promise<void> {
    if (this.importing || this.selecting) {
      return
    }
    this.importing = true
    const group = this.scope === ALL ? '' : this.scope
    let added = 0
    let skipped = 0
    try {
      const paths = await chooseDocuments(this.context, 'Markdown|.md,.markdown,.txt', 50)
      if (!paths.length) {
        return
      }
      for (const path of Array.from(new Set<string>(paths))) {
        let raw: string
        try {
          raw = await readDocument(path, NOTE_LIMIT)
        } catch (e) {
          skipped++
          continue
        }
        const id = this.library.save('', raw, group)
        added++
        if (paths.length === 1) {
          this.query = ''
          this.open(id)
          return
        }
      }
      this.toast(paths.length === 1 ? '请选择 2 MiB 以内的 UTF-8 笔记' :
        '已导入 ' + added + ' 篇笔记' + (skipped ? '，跳过 ' + skipped + ' 个不可用文件' : ''))
    } catch (e) {
      this.toast('已导入 ' + added + ' 篇，导入中断，请检查文件权限或可用空间')
    } finally {
      this.importing = false
      if (added > 0) {
        this.query = ''
        this.refresh()
      }
    }
  }

  private open(id: string): void {
    this.getUIContext().getRouter().pushUrl({ url: 'pages/Editor', params: { id: id } })
  }

  private beginSelection(id: string = ''): void {
    if (this.searching || !this.count) {
      return
    }
    this.selected = new Set<string>(id ? [id] : [])
    this.getUIContext().animateTo({ duration: this.reduce ? 0 : 150 }, () => this.selecting = true)
  }

  private endSelection(): void {
    if (this.selecting) {
      this.selected.clear()
      this.getUIContext().animateTo({ duration: this.reduce ? 0 : 150 }, () => this.selecting = false)
    }
  }

  private tap(row: Note): void {
    if (this.selecting) {
      if (this.selected.has(row.id)) {
        this.selected.delete(row.id)
      } else {
        this.selected.add(row.id)
      }
    } else {
      this.open(row.id)
    }
  }

  private toggleAll(): void {
    const next = new Set<string>()
    if (this.selected.size !== this.count) {
      for (let i = 0; i < this.rows.totalCount(); i++) {
        next.add(this.rows.getData(i).id)
      }
    }
    this.selected = next
  }

  private update(ids: string[], op: string, groupId: string = ''): void {
    if (!ids.length || this.searching) {
      return
    }
    try {
      if (op === 'duplicate') {
        this.library.duplicate(ids[0])
        this.toast('已创建副本')
      } else {
        this.library.update(ids, op, groupId)
      }
      this.refresh()
    } catch (e) {
      this.toast('操作未完成，请检查笔记状态和剩余空间')
    }
  }

  private confirmRemoval(ids: string[]): void {
    if (!ids.length || this.searching || this.importing) {
      return
    }
    const revision = this.revision
    const remaining = new Set<string>(ids)
    let subject = ids.length + ' 篇笔记'
    for (let i = 0; remaining.size && i < this.rows.totalCount(); i++) {
      const row = this.rows.getData(i)
      if (remaining.delete(row.id) && ids.length === 1) {
        subject = '「' + row.title + '」'
      }
    }
    if (remaining.size > 0) {
      return
    }
    this.getUIContext().showAlertDialog({
      title: '永久删除' + subject + '？',
      message: '此操作无法撤销。',
      primaryButton: { value: '取消', action: () => {} },
      secondaryButton: { value: '永久删除', action: () => {
        if (this.revision === revision) {
          this.update(ids, 'delete')
        }
      } }
    })
  }

  private actions(row: Note): MenuElement[] {
    const ids: string[] = [row.id]
    return [
      { value: '多选', action: () => this.beginSelection(row.id) },
      { value: row.pinned ? '取消置顶' : '置顶', action: () => this.update(ids, 'pin') },
      { value: '创建副本', action: () => this.update(ids, 'duplicate') },
      { value: '移到分组', action: () => this.showGroups(ids, row.groupId) },
      { value: '永久删除', action: () => this.confirmRemoval(ids) }
    ]
  }

  private showGroups(ids: string[], current: string): void {
    this.moveTargets = ids
    this.moving = ids.length > 0
    this.current = current
    this.panel = true
  }

  private select(id: string): void {
    this.panel = false
    if (this.moving) {
      if (this.current !== id) {
        this.update(this.moveTargets, 'move', id)
      }
    } else {
      this.scope = id
      this.query = ''
      this.refresh()
    }
  }

  private saveGroup(id: string, name: string): boolean {
    try {
      const key = this.library.saveGroup(id, name)
      if (id) {
        this.refresh()
      } else {
        this.select(key)
      }
      return true
    } catch (e) {
      this.toast((e as Error).message || '分组保存失败')
      return false
    }
  }

  private removeGroup(id: string): void {
    try {
      this.library.removeGroup(id)
      if (this.scope === id) {
        this.select('')
      } else {
        this.refresh()
      }
    } catch (e) {
      this.toast('分组删除失败')
    }
  }

  private sort(order: NoteOrder): void {
    this.order = order
    saveOption(this.context, 'order', order).catch(() => this.toast('排序偏好保存失败'))
    this.refresh()
  }

  private search(query: string): void {
    if (this.selecting || this.query === query) {
      return
    }
    this.query = query
    this.cancelSearch()
    this.searching = true
    this.pending = setTimeout(() => this.refresh(), 160)
  }

  private toggleView(): void {
    this.getUIContext().animateTo({ duration: this.reduce ? 0 : 180 }, () => this.cards = !this.cards)
    saveOption(this.context, 'cards', this.cards).catch(() => this.toast('视图偏好保存失败'))
  }

  @Builder
  groups() {
    GroupPanel({ items: this.items, current: this.current, moving: this.moving,
      choose: (id: string) => this.select(id), remove: (id: string) => this.removeGroup(id),
      save: (id: string, name: string) => this.saveGroup(id, name), close: () => this.panel = false })
  }

  build() {
    Stack({ alignContent: Alignment.BottomEnd }) {
      Column({ space: 12 }) {
        if (this.selecting) {
          SelectionBar({
            total: this.count, count: this.selected.size,
            cancel: () => this.endSelection(), toggleAll: () => this.toggleAll(),
            organize: () => this.showGroups(Array.from(this.selected), ALL),
            remove: () => this.confirmRemoval(Array.from(this.selected))
          }).transition(TransitionEffect.OPACITY)
        } else {
          ShelfToolbar({
            wide: this.wide, create: () => this.create(''),
            heading: this.heading, query: this.query, order: this.order, cards: this.cards,
            selectable: !this.searching && this.count > 0, groups: () => this.showGroups([], this.scope),
            sort: (order: NoteOrder) => this.sort(order), search: (query: string) => this.search(query),
            toggle: () => this.toggleView(), importNote: () => this.importNote(), select: () => this.beginSelection()
          })
        }
        if (this.searching || this.importing) {
          LoadingProgress().width(32).height(32).color($r('app.color.primary'))
        } else if (this.count === 0) {
          EmptyState({ title: this.query ? '没有搜索结果' : '写下第一篇笔记',
            hint: this.query ? '试试其他关键词。' : '新建一篇笔记，或导入 Markdown 文件。' })
        } else {
          List({ space: 10 }) {
            LazyForEach(this.rows, (row: Note) => {
              ListItem() {
                NoteCard({ note: row, cards: this.cards, actions: this.actions(row),
                  selecting: this.selecting, checked: this.selected.has(row.id),
                  open: () => this.tap(row), select: () => this.selecting ? this.tap(row) : this.beginSelection(row.id) })
              }.padding({ left: 10, right: 10 })
            }, (row: Note) => row.id + ':' + row.modifiedAt)
          }.lanes(this.cards ? this.columns : 1).layoutWeight(1).width('100%')
            .scrollBar(BarState.Auto).contentEndOffset(this.selecting || this.wide ? 16 : 92)
        }
      }.padding({ top: 12 }).width('100%').height('100%')
      if (!this.selecting && !this.wide) {
        Button('+', { type: ButtonType.Circle }).fontSize(32).width(60).height(60).margin(20)
          .fontColor($r('app.color.on_primary')).backgroundColor($r('app.color.primary'))
          .accessibilityText('新建笔记').onClick(() => this.create(''))
      }
    }.width('100%').height('100%').backgroundColor($r('app.color.paper'))
      .enabled(!this.importing)
      .bindSheet($$this.panel, this.groups(), { height: SheetSize.LARGE, showClose: false })
      .onAreaChange((_, area) => {
        const width = Number(area.width)
        this.wide = width >= 680
        this.columns = width >= 1280 ? 4 : width >= 900 ? 3 : width >= 420 ? 2 : 1
      })
  }
}
