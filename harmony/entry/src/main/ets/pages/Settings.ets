import { common } from '@kit.AbilityKit'
import { Header, Segmented } from '../common/Controls'
import { FontSettings } from '../common/FontSettings'
import { appearance, saveAppearance, saveOption } from '../common/Preferences'

@Entry
@Component
struct Settings {
  @StorageProp('uiFont') uiFont: string = ''
  @StorageProp('reduceMotion') reduce: boolean = false
  private context = this.getUIContext().getHostContext() as common.UIAbilityContext
  @State mode: number = 0

  aboutToAppear(): void {
    this.mode = appearance(this.context)
  }

  build() {
    Column({ space: 18 }) {
      Header({ title: '设置' }).width('100%').constraintSize({ maxWidth: 820 }).padding({ left: 16, right: 16 })
      Scroll() {
        Column({ space: 16 }) {
          Column({ space: 12 }) {
            Text('外观').fontFamily(this.uiFont).fontSize(16).fontColor($r('app.color.ink')).fontWeight(FontWeight.Medium)
            Segmented({
              names: ['跟随系统', '浅色', '深色'], selected: this.mode,
              change: (value: number) => {
                this.mode = value
                saveAppearance(this.context, value)
              }
            })
            Row() {
              Text('减少动画').fontFamily(this.uiFont).fontSize(16).fontColor($r('app.color.ink')).layoutWeight(1)
              Toggle({ type: ToggleType.Switch, isOn: this.reduce }).selectedColor($r('app.color.primary'))
                .accessibilityText('减少动画').onChange((value: boolean) => {
                  AppStorage.setOrCreate('reduceMotion', value)
                  saveOption(this.context, 'reduceMotion', value).catch(() => {
                    this.getUIContext().getPromptAction().showToast({ message: '动画偏好保存失败' })
                  })
                })
            }.width('100%')
          }.alignItems(HorizontalAlign.Start).padding(16).backgroundColor($r('app.color.surface')).borderRadius(16)
          FontSettings()
          Row() {
            Text('插件中心').fontFamily(this.uiFont).fontSize(16).fontColor($r('app.color.ink')).layoutWeight(1)
            Text() {
              Span('发现与管理').fontFamily(this.uiFont)
              Span('  ›')
            }.fontSize(14).fontColor($r('app.color.primary'))
          }.width('100%').padding(18).backgroundColor($r('app.color.surface')).borderRadius(16)
            .focusable(true).onClick(() => this.getUIContext().getRouter().pushUrl({ url: 'pages/Plugins' }))
          Row() {
            Text('墨页 · 0.1.0').fontFamily(this.uiFont).fontSize(14).fontColor($r('app.color.sub')).layoutWeight(1)
            Text() {
              Span('源代码与许可').fontFamily(this.uiFont)
              Span('  ›')
            }.fontSize(14).fontColor($r('app.color.primary'))
          }.width('100%').padding(18).backgroundColor($r('app.color.surface')).borderRadius(16)
            .focusable(true).onClick(() => this.getUIContext().getRouter().pushUrl({ url: 'pages/License' }))
        }.width('100%').constraintSize({ maxWidth: 820 }).padding({ left: 16, right: 16 })
      }.width('100%').layoutWeight(1).align(Alignment.Top).scrollBar(BarState.Auto)
    }.width('100%').height('100%').padding({ top: 16, bottom: 16 }).backgroundColor($r('app.color.paper'))
  }
}
