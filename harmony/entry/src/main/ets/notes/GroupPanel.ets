import { Action } from '../common/Controls'
import { ALL, Category } from './LibraryIndex'

@Component
export struct GroupPanel {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop items: Category[] = []
  @Prop current: string = ALL
  @Prop moving: boolean = false
  @State editing: boolean = false
  @State editId: string = ''
  @State name: string = ''
  choose: (id: string) => void = () => {}
  save: (id: string, name: string) => boolean = () => false
  remove: (id: string) => void = () => {}
  close: () => void = () => {}

  private edit(id: string, name: string): void {
    this.editId = id
    this.name = name
    this.editing = true
  }

  private actions(item: Category): MenuElement[] {
    return [
      { value: '重命名', action: () => this.edit(item.id, item.name) },
      { value: '删除分组', action: () => {
        this.getUIContext().showAlertDialog({
          title: '删除「' + item.name + '」？',
          message: '保留所有笔记，移至未分类。',
          primaryButton: { value: '取消', action: () => {} },
          secondaryButton: { value: '删除分组', action: () => this.remove(item.id) }
        })
      } }
    ]
  }

  @Builder
  category(item: Category) {
    Row({ space: 6 }) {
      Row({ space: 10 }) {
        Text(item.name).fontFamily(this.uiFont).fontSize(17).maxLines(2).layoutWeight(1)
          .textOverflow({ overflow: TextOverflow.Ellipsis })
          .fontColor(this.current === item.id ? $r('app.color.primary') : $r('app.color.ink'))
        Text(item.count.toString()).fontFamily(this.uiFont).fontSize(14).fontColor($r('app.color.sub'))
      }.layoutWeight(1).constraintSize({ minHeight: 52 }).accessibilityGroup(true)
        .accessibilitySelected(this.current === item.id).focusable(true).onClick(() => this.choose(item.id))
      if (!this.moving && item.id !== ALL && item.id !== '') {
        Button('···').width(44).height(44).fontColor($r('app.color.sub')).backgroundColor(Color.Transparent)
          .bindMenu(this.actions(item)).accessibilityText('管理' + item.name)
      }
    }.padding({ left: 14, right: 12 }).borderRadius(12).width('100%')
      .backgroundColor(this.current === item.id ? $r('app.color.tint') : $r('app.color.surface'))
  }

  build() {
    Column({ space: 12 }) {
      Row() {
        Text(this.editing ? (this.editId ? '重命名' : '新建分组') : this.moving ? '移到分组' : '笔记分组')
          .fontFamily(this.uiFont).fontColor($r('app.color.ink')).fontSize(22).fontWeight(FontWeight.Bold).layoutWeight(1)
        Action({ text: this.editing ? '取消' : '完成', tap: () => {
          if (this.editing) {
            this.editing = false
          } else {
            this.close()
          }
        } })
      }.width('100%').padding({ left: 20, right: 20 })
      if (this.editing) {
        Row({ space: 10 }) {
          TextInput({ text: this.name, placeholder: '分组名称' }).fontFamily(this.uiFont).layoutWeight(1)
            .fontColor($r('app.color.ink')).backgroundColor($r('app.color.surface')).maxLength(64)
            .onChange((value: string) => this.name = value)
          Action({ text: '保存', primary: true, tap: () => {
            if (this.save(this.editId, this.name)) {
              this.editing = false
            }
          } }).enabled(this.name.trim().length > 0)
        }.width('100%').padding({ left: 20, right: 20 })
      } else {
        if (!this.moving) {
          Action({ text: '＋ 新建分组', primary: true, tap: () => this.edit('', '') }).margin({ left: 20 })
        }
        List({ space: 6 }) {
          ForEach(this.items, (item: Category) => {
            if (!this.moving || item.id !== ALL) {
              ListItem() { this.category(item) }.padding({ left: 16, right: 16 })
            }
          }, (item: Category) => JSON.stringify(item))
        }.width('100%').layoutWeight(1).scrollBar(BarState.Auto)
      }
    }.alignItems(HorizontalAlign.Start).width('100%').height('100%').padding({ top: 20, bottom: 20 }).backgroundColor($r('app.color.paper'))
  }
}
