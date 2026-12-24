import { Rows } from '../common/Rows'
import { common } from '@kit.AbilityKit'
import { Action, EmptyState, Header, Segmented } from '../common/Controls'
import { choose, read } from '../common/Files'
import { Notebook, Note, NOTE_LIMIT } from '../notes/Notebook'

@Entry
@Component
struct Index {
  @StorageProp('uiFont') uiFont: string = ''
  private context = this.getUIContext().getHostContext() as common.UIAbilityContext
  private library = new Notebook(this.context.filesDir)
  private rows = new Rows<Note>()
  @State count: number = 0
  @State query: string = ''
  @State trash: boolean = false
  @State cards: boolean = false
  private pending: number = -1

  onPageShow(): void {
    const template = AppStorage.get<string>('pluginResult')
    if (template) {
      AppStorage.delete('pluginResult')
      this.create(template)
    }
    this.refresh()
  }

  aboutToDisappear(): void {
    clearTimeout(this.pending)
  }

  private toast(message: string): void {
    this.getUIContext().getPromptAction().showToast({ message: message })
  }

  private refresh(): void {
    try {
      this.rows.replace(this.library.list(this.query, this.trash))
      this.count = this.rows.totalCount()
    } catch (e) {
      this.toast('笔记索引读取失败')
    }
  }

  private create(text: string): void {
    try {
      const id = this.library.save('', text)
      this.trash = false
      this.query = ''
      this.open(id)
    } catch (e) {
      this.toast('无法保存，请检查空间和文件大小')
    }
  }

  private async importNote(): Promise<void> {
    try {
      const path = await choose(this.context, 'Markdown|.md,.markdown,.txt')
      if (path) {
        this.create(read(path, NOTE_LIMIT))
      }
    } catch (e) {
      this.toast('请选择 2 MiB 以内的 UTF-8 笔记')
    }
  }

  private open(id: string): void {
    this.getUIContext().getRouter().pushUrl({ url: 'pages/Editor', params: { id: id } })
  }

  private update(row: Note, op: string): void {
    try {
      this.library.update(row.id, op)
      this.refresh()
    } catch (e) {
      this.toast('笔记修改失败')
    }
  }

  private actions(row: Note): MenuElement[] {
    if (!this.trash) {
      return [
        { value: row.pinned ? '取消置顶' : '置顶', action: () => this.update(row, 'pin') },
        { value: '移到回收站', action: () => this.update(row, 'trash') }
      ]
    }
    return [
      { value: '恢复', action: () => this.update(row, 'trash') },
      { value: '永久删除', action: () => {
        this.getUIContext().showAlertDialog({
          title: '永久删除「' + row.title + '」？', message: '删除后将无法恢复。',
          primaryButton: { value: '取消', action: () => {} },
          secondaryButton: { value: '删除', action: () => this.update(row, 'delete') }
        })
      } }
    ]
  }

  @Builder
  card(row: Note) {
    Row({ space: 8 }) {
      Column({ space: 8 }) {
        Text((row.pinned ? '置顶 · ' : '') + row.title).fontFamily(this.uiFont)
          .fontColor($r('app.color.ink')).fontWeight(FontWeight.Medium).fontSize(17)
          .maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(row.excerpt || (this.trash ? '点按恢复' : '空白笔记')).fontFamily(this.uiFont)
          .maxLines(this.cards ? 3 : 1).fontSize(14).fontColor($r('app.color.sub'))
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        Text(new Date(row.modified).toLocaleDateString()).fontFamily(this.uiFont).fontColor($r('app.color.sub')).fontSize(12)
      }.alignItems(HorizontalAlign.Start).layoutWeight(1)
      Button('···').fontSize(16).width(42).height(42).backgroundColor(Color.Transparent)
        .fontColor($r('app.color.sub')).accessibilityText('更多操作').bindMenu(this.actions(row))
    }
    .padding(14).height(this.cards ? 146 : 102).borderRadius(14).width('100%')
    .backgroundColor($r('app.color.surface'))
    .onClick(() => this.trash ? this.update(row, 'trash') : this.open(row.id))
  }

  build() {
    Column({ space: 12 }) {
      Header({ title: this.trash ? '回收站' : '我的笔记', back: false, action: '设置',
        tap: () => this.getUIContext().getRouter().pushUrl({ url: 'pages/Settings' }) })
      Row({ space: 10 }) {
        Action({ text: '新建', primary: true, tap: () => this.create('') })
        Action({ text: '导入', tap: () => this.importNote() })
        Blank()
        Action({ text: this.trash ? '我的笔记' : '回收站', tap: () => {
          this.trash = !this.trash
          this.query = ''
          this.refresh()
        } })
      }.width('100%')
      Row({ space: 12 }) {
        Search({ value: this.query, placeholder: '搜索标题和摘要' })
          .textFont({ family: this.uiFont }).placeholderFont({ family: this.uiFont }).layoutWeight(1).height(44)
          .onChange((query: string) => {
            this.query = query
            clearTimeout(this.pending)
            this.pending = setTimeout(() => this.refresh(), 140)
          })
        Column() {
          Segmented({ names: ['列表', '卡片'], selected: this.cards ? 1 : 0, change: (index: number) => {
            this.getUIContext().animateTo({ duration: 185 }, () => this.cards = index === 1)
          } })
        }.width(120)
      }.width('100%')
      if (this.count === 0) {
        EmptyState({ title: this.query ? '没有搜索结果' : this.trash ? '回收站为空' : '写下第一篇笔记',
          hint: this.query ? '试试其他关键词。' : this.trash ? '删除的笔记会显示在这里。' : '从空白页开始，或导入 Markdown 文件。' })
      } else {
        List({ space: 10 }) {
          LazyForEach(this.rows, (row: Note) => {
            ListItem() { this.card(row) }
          }, (row: Note) => row.id + row.modified + row.pinned.toString() + row.trash.toString())
        }.lanes(this.cards ? 3 : 1, 10).layoutWeight(1).width('100%')
      }
    }.padding(26).width('100%').height('100%').backgroundColor($r('app.color.paper'))
  }
}
