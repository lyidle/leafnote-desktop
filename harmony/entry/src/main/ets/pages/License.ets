import { common } from '@kit.AbilityKit'
import { Header, Segmented } from '../common/Controls'
import { decode } from '../common/Files'

@Entry
@Component
struct License {
  @StorageProp('uiFont') uiFont: string = ''
  private context = this.getUIContext().getHostContext() as common.UIAbilityContext
  private scroll: Scroller = new Scroller()
  @State selected: number = 0
  @State contents: string[] = []

  aboutToAppear(): void {
    this.load(0)
  }

  private load(index: number): void {
    this.selected = index
    try {
      let text: string
      if (index === 2) {
        const wenkai = decode(this.context.resourceManager.getRawFileContentSync('OFL-LXGW.txt'))
        const mochi = decode(this.context.resourceManager.getRawFileContentSync('OFL.txt'))
        text = '霞鹜文楷 · LXGW WenKai Regular · SIL OFL 1.1\nhttps://github.com/lxgw/LxgwWenKai\n\n' +
          wenkai + '\n\nMochi Mono Regular · SIL OFL 1.1\nhttps://github.com/Euphrosina/mochi-mono\n\n' + mochi
      } else {
        const file = index === 0 ? 'LICENSE' : 'THIRD-PARTY.txt'
        text = decode(this.context.resourceManager.getRawFileContentSync(file))
      }
      this.contents = text.replace(/\r\n/g, '\n').split('\n\n')
    } catch (e) {
      this.contents = ['无法读取许可文件，请在源码仓库查看。']
    }
  }

  build() {
    Column({ space: 12 }) {
      Column({ space: 12 }) {
        Header({ title: '源代码与许可' })
        Text('https://github.com/lyidle/leafnote-desktop').fontFamily(this.uiFont).fontSize(14).fontColor($r('app.color.primary'))
          .copyOption(CopyOptions.LocalDevice)
        Segmented({
          names: ['GNU GPL v3', '第三方声明', '字体许可'], selected: this.selected,
          change: (value: number) => {
            this.scroll.scrollToIndex(0)
            this.load(value)
          }
        })
      }.width('100%').constraintSize({ maxWidth: 820 }).padding({ left: 16, right: 16 })
      List({ space: 10, scroller: this.scroll }) {
        ForEach(this.contents, (part: string) => {
          ListItem() {
            Text(part).fontFamily(this.uiFont).fontSize(14).fontColor($r('app.color.ink')).copyOption(CopyOptions.LocalDevice)
              .width('100%').constraintSize({ maxWidth: 820 }).padding({ left: 16, right: 16 })
          }.width('100%').align(Alignment.Top)
        }, (part: string, index: number) => this.selected.toString() + '-' + index.toString())
      }.layoutWeight(1).width('100%').scrollBar(BarState.Auto)
    }.width('100%').height('100%').padding({ top: 16, bottom: 16 }).backgroundColor($r('app.color.paper'))
  }
}
