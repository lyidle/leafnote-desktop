import { common } from '@kit.AbilityKit'
import { Segmented } from './Controls'
import { WENKAI, MOCHI, selectFont } from './Fonts'

@Component
export struct FontSettings {
  private context = this.getUIContext().getHostContext() as common.UIAbilityContext
  @StorageProp('uiFont') uiFont: string = ''
  @StorageProp('fontBusy') busy: boolean = false
  @StorageProp('fontIssue') issue: string = ''

  private selected(family: string): number {
    return family === MOCHI ? 1 : family === WENKAI ? 0 : -1
  }

  build() {
    Column({ space: 12 }) {
      Text('应用字体').fontFamily(this.uiFont).fontSize(16).fontWeight(FontWeight.Medium).fontColor($r('app.color.ink'))
      Segmented({
        names: ['霞鹜文楷', MOCHI], selected: this.selected(this.uiFont),
        change: (value: number) => selectFont(this.context, 'uiFont', value)
      }).enabled(!this.busy)
      if (this.busy || this.issue) {
        Text(this.busy ? '正在应用字体…' : this.issue).fontFamily(this.uiFont).fontSize(14)
          .fontColor(this.busy ? $r('app.color.sub') : $r('app.color.danger'))
      }
    }.alignItems(HorizontalAlign.Start).width('100%').padding(16)
      .backgroundColor($r('app.color.surface')).borderRadius(16)
  }
}
