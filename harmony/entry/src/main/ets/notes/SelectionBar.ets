import { Action } from '../common/Controls'

@Component
export struct SelectionBar {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop total: number = 0
  @Prop count: number = 0
  cancel: () => void = () => {}
  toggleAll: () => void = () => {}
  organize: () => void = () => {}
  remove: () => void = () => {}

  build() {
    Column({ space: 8 }) {
      Row({ space: 6 }) {
        Action({ text: '取消', tap: this.cancel })
        Text('已选 ' + this.count + ' / ' + this.total).fontFamily(this.uiFont)
          .fontColor($r('app.color.ink')).fontWeight(FontWeight.Medium).layoutWeight(1)
          .textAlign(TextAlign.Center).minFontSize(12).maxFontSize(18).maxLines(1)
        Action({ text: this.count === this.total ? '取消全选' : '全选', tap: this.toggleAll })
          .accessibilityDescription('仅限当前筛选结果')
      }.width('100%')
      Row() {
        Action({ text: '移到分组', tap: this.organize })
        Blank()
        Action({ text: '永久删除', danger: true, tap: this.remove })
      }.width('100%').enabled(this.count > 0).opacity(this.count > 0 ? 1 : 0.45)
    }.width('100%').padding({ left: 12, right: 12, top: 8, bottom: 8 })
  }
}
