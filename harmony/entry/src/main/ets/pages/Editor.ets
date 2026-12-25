import { common } from '@kit.AbilityKit'
import { request } from '../common/Core'
import { Action, Segmented } from '../common/Controls'
import { exportText } from '../common/Files'
import { Notebook } from '../notes/Notebook'
import { EditHistory, Snapshot, TOOLS } from '../notes/Editing'
import { findLiteral } from '../notes/Find'
import { Preview } from '../notes/Preview'

interface Params {
  id: string
}

@Entry
@Component
struct Editor {
  @StorageProp('uiFont') uiFont: string = ''
  @StorageProp('reduceMotion') reduce: boolean = false
  private controller = new TextAreaController()
  private history = new EditHistory()
  private start: number = 0
  private end: number = 0
  private selectionTimer: number = -1
  @State inset: number = 24
  @State finding: boolean = false
  @State term: string = ''
  @State canUndo: boolean = false
  @State canRedo: boolean = false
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

  private snapshot(): Snapshot {
    return new Snapshot(this.body, this.start, this.end)
  }

  private edit(next: Snapshot, typing: boolean = false): void {
    if (next.text !== this.body) {
      this.history.record(this.snapshot(), typing)
      this.replace(next, typing)
    }
  }

  private step(forward: boolean): void {
    const next = this.history.step(this.snapshot(), forward)
    if (next) {
      this.replace(next, false)
    }
  }

  private restoreSelection(next: Snapshot): void {
    clearTimeout(this.selectionTimer)
    this.selectionTimer = setTimeout(() => {
      if (this.mode === 0 && this.body === next.text) {
        this.start = next.start
        this.end = next.end
        if (next.start === next.end) {
          this.controller.caretPosition(next.start)
        } else {
          this.controller.setTextSelection(next.start, next.end)
        }
      }
    }, 16)
  }

  private replace(next: Snapshot, typing: boolean): void {
    this.body = next.text
    this.start = next.start
    this.end = next.end
    this.canUndo = this.history.canUndo()
    this.canRedo = this.history.canRedo()
    if (!typing && this.mode === 0) {
      this.restoreSelection(next)
    }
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

  private locate(forward: boolean): void {
    if (this.term.length === 0) {
      return
    }
    const hit = findLiteral(this.body, this.term, forward, this.start, this.end)
    if (hit < 0) {
      this.getUIContext().getPromptAction().showToast({ message: '没有找到匹配文字' })
      return
    }
    this.mode = 0
    this.getUIContext().getFocusController().requestFocus('leafnote-body')
    this.restoreSelection(new Snapshot(this.body, hit, hit + this.term.length))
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
    clearTimeout(this.selectionTimer)
    this.save()
  }

  onBackPress(): boolean {
    if (this.finding) {
      this.finding = false
      return true
    }
    return !this.save()
  }

  build() {
    Column({ space: 6 }) {
      Row({ space: 8 }) {
        Action({ text: '返回', tap: () => {
          if (this.save()) {
            this.getUIContext().getRouter().back()
          }
        } })
        Column() {
          Segmented({ names: ['编辑', '预览'], selected: this.mode, change: (mode: number) => {
            const selection = this.snapshot()
            this.getUIContext().animateTo({ duration: this.reduce ? 0 : 170 }, () => this.mode = mode)
            if (mode === 0) {
              this.restoreSelection(selection)
            }
          } })
        }.layoutWeight(1).constraintSize({ maxWidth: 500 })
        Action({ text: '导出', tap: () => this.exportNote() }).enabled(this.ready)
      }.width('100%').justifyContent(FlexAlign.SpaceBetween).padding({ left: 20, right: 20 })
      if (this.finding) {
        Row({ space: 4 }) {
          TextInput({ text: this.term, placeholder: '笔记内查找' }).maxLength(160)
            .fontFamily(this.uiFont).placeholderFont({ family: this.uiFont })
            .fontColor($r('app.color.ink')).backgroundColor($r('app.color.surface')).layoutWeight(1)
            .onChange((text: string) => this.term = text).onSubmit(() => this.locate(true))
          Action({ text: '上一处', tap: () => this.locate(false) }).enabled(this.term.length > 0)
          Action({ text: '下一处', tap: () => this.locate(true) }).enabled(this.term.length > 0)
        }.width('100%').padding({ left: 12, right: 12 }).transition(TransitionEffect.OPACITY)
      }
      Stack() {
        if (this.ready && this.mode === 0) {
          TextArea({ text: this.body, placeholder: '写点什么…', controller: this.controller })
            .fontFamily(this.uiFont).placeholderFont({ family: this.uiFont }).enablePreviewText(false).id('leafnote-body')
            .fontSize(17).fontColor($r('app.color.ink')).width('100%').height('100%').barState(BarState.Auto)
            .backgroundColor($r('app.color.surface')).padding({ left: this.inset, right: this.inset, top: 16, bottom: 16 })
            .onTextSelectionChange((start: number, end: number) => {
              this.start = start
              this.end = end
            })
            .onChange((value: string) => {
              this.edit(new Snapshot(value, this.start, this.end), true)
            }).transition(TransitionEffect.OPACITY)
        } else if (this.ready) {
          Preview({ body: this.body, inset: this.inset, changed: (text: string) => this.edit(new Snapshot(text, this.start, this.end)) }).transition(TransitionEffect.OPACITY)
        }
      }.width('100%').layoutWeight(1).borderRadius(14).backgroundColor($r('app.color.surface')).clip(true)
      if (this.ready && this.mode === 0) {
        Scroll() {
          Row({ space: 4 }) {
            ForEach(TOOLS, (tool: string) => {
              Button(tool).fontFamily(this.uiFont).fontSize(15).height(42).borderRadius(10)
                .fontColor($r('app.color.primary')).backgroundColor($r('app.color.surface'))
                .onClick(() => this.edit(this.snapshot().format(tool)))
            }, (tool: string) => tool)
          }
        }.padding({ left: 12, right: 12 }).scrollable(ScrollDirection.Horizontal).scrollBar(BarState.Off).width('100%').align(Alignment.Start)
      }
      Row({ space: 6 }) {
        Action({ text: '撤销', tap: () => this.step(false) }).enabled(this.canUndo)
        Action({ text: '重做', tap: () => this.step(true) }).enabled(this.canRedo)
        Action({ text: this.finding ? '收起' : '查找', tap: () => {
          this.getUIContext().animateTo({ duration: this.reduce ? 0 : 160 }, () => {
            this.finding = !this.finding
            if (this.finding) {
              this.mode = 0
            }
          })
        } }).enabled(this.ready && (this.finding || this.body.length > 0))
        Text(this.status).fontFamily(this.uiFont).fontColor($r('app.color.sub')).fontSize(13).layoutWeight(1)
          .textAlign(TextAlign.End).onClick(() => this.save()).accessibilityDescription('立即保存')
      }.width('100%').padding({ left: 12, right: 12 })
    }.width('100%').height('100%').padding({ top: 16, bottom: 16 }).backgroundColor($r('app.color.paper'))
      .onAreaChange((_, area) => this.inset = Math.max(24, (Number(area.width) - 980) / 2))
  }
}
