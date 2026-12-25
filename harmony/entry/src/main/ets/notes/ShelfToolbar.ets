import { Action } from '../common/Controls'
import { NoteOrder } from './LibraryIndex'

@Component
export struct ShelfToolbar {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop heading: string = ''
  @Prop cards: boolean = false
  @Prop wide: boolean = false
  create: () => void = () => {}
  @Prop query: string = ''
  @Prop order: NoteOrder = NoteOrder.Latest
  @Prop selectable: boolean = false
  groups: () => void = () => {}
  select: () => void = () => {}
  toggle: () => void = () => {}
  importNote: () => void = () => {}
  sort: (order: NoteOrder) => void = () => {}
  search: (term: string) => void = () => {}

  private more(order: NoteOrder, selectable: boolean): MenuElement[] {
    const choices: MenuElement[] = [
      { value: (order === NoteOrder.Latest ? '✓ ' : '') + '修改时间', action: () => this.sort(NoteOrder.Latest) },
      { value: (order === NoteOrder.Title ? '✓ ' : '') + '标题', action: () => this.sort(NoteOrder.Title) },
      { value: (order === NoteOrder.Oldest ? '✓ ' : '') + '最早修改', action: () => this.sort(NoteOrder.Oldest) },
      { value: '导入文件', action: this.importNote },
      { value: '插件模板', action: () => this.getUIContext().getRouter().pushUrl({ url: 'pages/Plugins' }) },
      { value: '设置', action: () => this.getUIContext().getRouter().pushUrl({ url: 'pages/Settings' }) }
    ]
    if (selectable) {
      choices.unshift({ value: '多选', action: this.select })
    }
    return choices
  }

  build() {
    Column({ space: 12 }) {
      Row({ space: 6 }) {
        Row({ space: 6 }) {
          Text(this.heading).fontFamily(this.uiFont).fontWeight(FontWeight.Bold).fontColor($r('app.color.ink'))
            .maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis }).fontSize(28).flexShrink(1)
          Text('⌄').fontSize(22).fontColor($r('app.color.sub'))
        }.layoutWeight(1).height(54).focusable(true).accessibilityGroup(true).accessibilityDescription('打开笔记分组')
          .onClick(this.groups)
        if (this.wide) {
          Action({ text: '新建笔记', primary: true, tap: this.create })
          Action({ text: '导入', tap: this.importNote })
          Action({ text: '多选', tap: this.select }).enabled(this.selectable)
        }
        Button(this.cards ? '列表' : '卡片').fontFamily(this.uiFont).fontSize(14).fontColor($r('app.color.primary'))
          .backgroundColor(Color.Transparent).height(44).padding({ left: 6, right: 6 }).onClick(this.toggle)
        Button('···').width(44).height(44).fontColor($r('app.color.ink')).backgroundColor($r('app.color.surface'))
          .accessibilityText('更多').bindMenu(this.more(this.order, this.selectable))
      }.width('100%')
      Search({ value: this.query, placeholder: '搜索标题或正文' })
        .textFont({ family: this.uiFont }).placeholderFont({ family: this.uiFont }).width('100%').height(44)
        .backgroundColor($r('app.color.surface')).maxLength(160).onChange(this.search)
    }.width('100%').padding({ left: 20, right: 20 })
  }
}
