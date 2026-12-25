import { Note } from './LibraryIndex'

@Component
export struct NoteCard {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop cards: boolean = true
  @Prop selecting: boolean = false
  @Prop checked: boolean = false
  note: Note = new Note()
  actions: MenuElement[] = []
  open: () => void = () => {}
  select: () => void = () => {}

  build() {
    Column({ space: 6 }) {
      Column({ space: 8 }) {
        Text((this.note.pinned ? '置顶 · ' : '') + this.note.title).fontFamily(this.uiFont)
          .fontColor(this.note.pinned ? $r('app.color.primary') : $r('app.color.ink'))
          .fontWeight(FontWeight.Bold).fontSize(18).maxLines(this.cards ? 2 : 1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
        if (this.note.excerpt) {
          Text(this.note.excerpt)
            .fontFamily(this.uiFont).maxLines(this.cards ? 3 : 2).fontSize(14).fontColor($r('app.color.sub'))
            .textOverflow({ overflow: TextOverflow.Ellipsis })
        }
      }.alignItems(HorizontalAlign.Start).width('100%').constraintSize({ minHeight: this.cards ? 94 : 40 })
        .focusable(true).accessibilityGroup(true).onClick(this.open)
        .gesture(LongPressGesture().onAction(this.select))
      Row() {
        Text(new Date(this.note.modifiedAt).toLocaleDateString()).fontFamily(this.uiFont).fontColor($r('app.color.sub'))
          .minFontSize(10).maxFontSize(13).maxLines(1).layoutWeight(1)
        if (this.selecting) {
          Button(this.checked ? '✓' : '○').width(44).height(44).fontSize(21)
            .fontColor($r('app.color.primary')).backgroundColor(Color.Transparent)
            .accessibilityText(this.checked ? '取消选择' : '选择').accessibilitySelected(this.checked)
            .onClick(this.open)
        } else {
          Button('···').fontSize(16).width(44).height(44).backgroundColor(Color.Transparent)
            .fontColor($r('app.color.sub')).accessibilityText('笔记操作').bindMenu(this.actions)
        }
      }.width('100%')
    }
    .padding({ top: 16, left: 14, right: 8, bottom: 4 }).borderRadius(16).width('100%')
    .backgroundColor(this.checked ? $r('app.color.tint') : $r('app.color.surface'))
  }
}
