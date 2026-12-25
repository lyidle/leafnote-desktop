import { common } from '@kit.AbilityKit'
import { now, request } from '../common/Core'
import { Catalog, Plugin } from '../plugins/Catalog'
import { PluginCard } from '../plugins/Card'
import { Action, EmptyState, Header, Segmented } from '../common/Controls'

@Entry
@Component
struct Plugins {
  @StorageProp('uiFont') uiFont: string = ''
  private catalog = new Catalog(this.getUIContext().getHostContext() as common.UIAbilityContext)
  @State tab: number = 0
  @State query: string = ''
  @State source: string = '内置目录'
  @State items: Plugin[] = []
  @State busy: boolean = false
  @State ready: boolean = false
  @State revision: number = 0

  aboutToAppear(): void {
    try {
      this.catalog.open()
      this.ready = true
      this.search()
    } catch (e) {
      this.toast('无法读取插件记录')
    }
  }

  private search(): void {
    this.items = this.catalog.list(this.tab === 1, this.query)
  }

  private toast(message: string): void {
    this.getUIContext().getPromptAction().showToast({ message: message })
  }

  private async refresh(local: boolean): Promise<void> {
    if (this.busy) {
      return
    }
    this.busy = true
    try {
      if (await this.catalog.refresh(local)) {
        this.source = local ? '本地目录' : '社区目录'
        this.revision++
        this.search()
      }
    } catch (e) {
      this.toast('无法读取目录，继续使用原目录')
    } finally {
      this.busy = false
    }
  }

  private change(op: string, item: Plugin): void {
    if (op === 'apply') {
      const body = request('apply', item.id, now())
      if (body.length > 0) {
        AppStorage.setOrCreate('pluginResult', body)
        this.getUIContext().getRouter().back({ url: 'pages/Index' })
      }
      return
    }
    if (op === 'remove') {
      this.getUIContext().showAlertDialog({
        title: '移除「' + item.name + '」？', message: '已应用的内容会保留。',
        primaryButton: { value: '取消', action: () => {} },
        secondaryButton: { value: '移除', action: () => this.commit(op, item) }
      })
      return
    }
    this.commit(op, item)
  }

  private commit(op: string, item: Plugin): void {
    try {
      this.catalog.change(op, item)
      if (op === 'subscribe' && !item.installed) {
        this.toast('已订阅，可在「已安装」中启用')
      }
    } catch (e) {
      this.toast('操作未保存，请检查插件来源、数量或可用空间')
    }
    this.revision++
    this.search()
  }

  build() {
    Column({ space: 12 }) {
      Column({ space: 12 }) {
        Header({ title: '插件中心', action: '刷新', tap: () => this.refresh(false) })
        Segmented({ names: ['发现', '已安装'], selected: this.tab, change: (index: number) => {
          this.tab = index
          this.search()
        } })
        Search({ value: this.query, placeholder: '名称、作者或描述' })
          .textFont({ family: this.uiFont }).placeholderFont({ family: this.uiFont }).height(44)
          .onChange((value: string) => {
            this.query = value
            this.search()
          })
        if (this.tab === 0) {
          Row({ space: 8 }) {
            Text(this.busy ? '正在读取…' : this.source).fontFamily(this.uiFont).layoutWeight(1).fontSize(14).fontColor($r('app.color.sub'))
            Action({ text: '导入目录', tap: () => this.refresh(true) })
            Action({ text: '内置', tap: () => {
              this.catalog.bundled()
              this.revision++
              this.source = '内置目录'
              this.search()
            } })
          }.width('100%').enabled(!this.busy)
        }
      }.width('100%').constraintSize({ maxWidth: 820 }).padding({ left: 16, right: 16 })
      if (this.items.length === 0) {
        EmptyState({ title: this.query ? '未找到插件' : '尚未安装插件', hint: '在“发现”中查看和订阅。' })
      } else {
        List({ space: 12 }) {
          ForEach(this.items, (item: Plugin) => {
            ListItem() {
              PluginCard({ item: item, manage: this.tab === 1, change: (op: string) => this.change(op, item) })
                .width('100%').constraintSize({ maxWidth: 820 }).padding({ left: 16, right: 16 })
            }.width('100%').align(Alignment.Top)
          }, (item: Plugin) => this.revision + ':' + this.tab + ':' + item.id)
        }.width('100%').layoutWeight(1).scrollBar(BarState.Auto).enabled(this.ready && !this.busy)
      }
    }.padding({ top: 16, bottom: 16 }).width('100%').height('100%').backgroundColor($r('app.color.paper'))
  }
}
