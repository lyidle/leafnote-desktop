import { common } from '@kit.AbilityKit'
import { request } from '../common/Core'
import { Action, Segmented } from '../common/Controls'
import { exportText } from '../common/Files'
import { Notebook } from '../notes/Notebook'
import { Preview } from '../notes/Preview'

interface Params {
  id: string
}

@Entry
@Component
struct Editor {
  @StorageProp('uiFont') uiFont: string = ''
  private context = this.getUIContext().getHostContext() as common.UIAbilityContext
  private library = new Notebook(this.context.filesDir)
  private noteId: string = ''
  private raw: string = ''
  private timer: number = -1
  private dirty: boolean = false
  @State ready: boolean = false
  @State mode: number = 0
  @State body: string = ''
  @State status: string = '正在读取…'

  aboutToAppear(): void {
    this.noteId = (this.getUIContext().getRouter().getParams() as Params).id
    try {
      this.raw = this.library.body(this.noteId)
      this.body = request('open', this.raw)
      this.ready = true
      this.status = '已保存'
    } catch (e) {
      this.status = '笔记读取失败'
    }
  }

  private changed(): void {
    this.dirty = true
    this.status = '编辑中'
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.save(), 450)
  }

  private save(): boolean {
    clearTimeout(this.timer)
    if (!this.dirty || !this.ready) {
      return true
    }
    try {
      const next = request('merge', this.raw, this.body)
      if (next !== this.raw) {
        this.library.save(this.noteId, next)
        this.raw = next
      }
      this.status = '已保存'
      this.dirty = false
      return true
    } catch (e) {
      this.status = '保存失败，请检查空间和 2 MiB 大小限制'
      return false
    }
  }

  private async exportNote(): Promise<void> {
    try {
      await exportText(this.context, request('filename', request('title', this.body)),
        request('merge', this.raw, this.body))
    } catch (e) {
      this.getUIContext().getPromptAction().showToast({ message: '未能导出笔记' })
    }
  }

  onPageHide(): void {
    this.save()
  }

  onBackPress(): boolean {
    return !this.save()
  }

  build() {
    Column({ space: 12 }) {
      Row({ space: 8 }) {
        Action({ text: '返回', tap: () => {
          if (this.save()) {
            this.getUIContext().getRouter().back()
          }
        } })
        Column() {
          Segmented({ names: ['编辑', '预览'], selected: this.mode, change: (mode: number) => {
            this.getUIContext().animateTo({ duration: 170 }, () => this.mode = mode)
          } })
        }.layoutWeight(1)
        Action({ text: '导出', tap: () => this.exportNote() }).enabled(this.ready)
      }.width('100%')
      Stack() {
        if (this.ready && this.mode === 0) {
          TextArea({ text: this.body, placeholder: '写点什么…' }).fontFamily(this.uiFont)
            .placeholderFont({ family: this.uiFont })
            .fontSize(17).fontColor($r('app.color.ink')).height('100%')
            .backgroundColor($r('app.color.surface')).padding(16)
            .onChange((value: string) => {
              this.body = value
              this.changed()
            }).transition(TransitionEffect.OPACITY)
        } else if (this.ready) {
          Preview({ body: $body, changed: () => this.changed() }).transition(TransitionEffect.OPACITY)
        }
      }.width('100%').layoutWeight(1).borderRadius(14).backgroundColor($r('app.color.surface')).clip(true)
      Text(this.status).fontFamily(this.uiFont).fontColor($r('app.color.sub')).fontSize(13)
    }.width('100%').height('100%').padding(24).backgroundColor($r('app.color.paper'))
  }
}
