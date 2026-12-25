@Component
export struct Segmented {
  names: string[] = []
  @Prop selected: number = 0
  @StorageProp('reduceMotion') reduce: boolean = false
  change: (index: number) => void = () => {}
  @StorageProp('uiFont') uiFont: string = ''
  @State vertical: boolean = false
  @State hovered: number = -1
  @State pressed: number = -1

  private horizontalWidth(): number {
    let widest = 0
    for (const name of this.names) {
      // Leave room for both CJK labels and the Latin font name before stacking.
      const width = name.replace(/[^\x00-\x7f]/g, 'XX').length * 8
      widest = Math.max(widest, width)
    }
    return (widest + 12) * this.names.length + 12
  }

  private fill(index: number): ResourceColor {
    if (index === this.pressed) {
      return index === this.selected ? '#33000000' : $r('app.color.tint')
    }
    if (index === this.hovered) {
      return index === this.selected ? '#33FFFFFF' : $r('app.color.tint')
    }
    return Color.Transparent
  }

  build() {
    Stack({ alignContent: Alignment.TopStart }) {
      Row()
        .height(42).width(this.vertical ? '100%' : (100 / this.names.length) + '%')
        .backgroundColor($r('app.color.primary')).borderRadius(10)
        .visibility(this.selected < 0 ? Visibility.Hidden : Visibility.Visible)
        .translate({ x: this.vertical ? 0 : (100 * this.selected) + '%', y: this.vertical ? 42 * this.selected : 0 })
        .animation({ duration: this.reduce ? 0 : 190, curve: Curve.EaseOut })
      Flex({ direction: this.vertical ? FlexDirection.Column : FlexDirection.Row }) {
        ForEach(this.names, (name: string, index: number) => {
          Button({ type: ButtonType.Normal, stateEffect: false }) {
            Text(name).fontFamily(this.uiFont).textAlign(TextAlign.Center)
              .minFontSize(12).maxFontSize(14).maxLines(2).wordBreak(WordBreak.BREAK_ALL)
              .fontWeight(index === this.selected ? FontWeight.Medium : FontWeight.Regular)
              .fontColor(index === this.selected ? $r('app.color.on_primary') :
                index === this.hovered || index === this.pressed ? $r('app.color.primary') : $r('app.color.sub'))
          }
          .height(42).width(this.vertical ? '100%' : (100 / this.names.length) + '%')
          .padding({ left: 6, right: 6, top: 4, bottom: 4 }).borderRadius(10)
          .hoverEffect(HoverEffect.None).backgroundColor(this.fill(index))
          .scale({ x: !this.reduce && this.pressed === index ? 0.96 : 1, y: !this.reduce && this.pressed === index ? 0.94 : 1 })
          .animation({ duration: this.reduce ? 0 : 100, curve: Curve.EaseOut })
          .accessibilityText(name).accessibilitySelected(index === this.selected)
          .onHover((inside: boolean) => {
            if (inside || this.hovered === index) {
              this.hovered = inside ? index : -1
            }
          })
          .onTouch((event: TouchEvent) => {
            if (event.type === TouchType.Down) {
              this.pressed = index
            } else if (event.type === TouchType.Up || event.type === TouchType.Cancel) {
              this.pressed = -1
            }
          })
          .onClick(() => {
            if (index !== this.selected) {
              this.change(index)
            }
          })
        }, (name: string) => name)
      }.width('100%').height(this.vertical ? 42 * this.names.length : 42)
    }.width('100%').padding(5).borderRadius(15).border({ width: 1, color: $r('app.color.line') })
      .onAreaChange((_, area) => this.vertical = Number(area.width) < this.horizontalWidth())
  }
}

@Component
export struct Action {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop text: string = ''
  primary: boolean = false
  danger: boolean = false
  tap: () => void = () => {}

  build() {
    Button(this.text).fontFamily(this.uiFont)
      .fontSize(14).height(40).padding({ left: 15, right: 15 }).borderRadius(12)
      .backgroundColor(this.primary ? $r('app.color.primary') : $r('app.color.surface'))
      .fontColor(this.primary ? $r('app.color.on_primary') : this.danger ? $r('app.color.danger') : $r('app.color.primary'))
      .onClick(this.tap)
  }
}

@Component
export struct Header {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop title: string = ''
  back: boolean = true
  @Prop action: string = ''
  tap: () => void = () => {}

  build() {
    Row({ space: 12 }) {
      if (this.back) {
        Action({ text: '返回', tap: () => this.getUIContext().getRouter().back() })
      }
      Text(this.title).fontFamily(this.uiFont).maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
        .layoutWeight(1).fontSize(22).fontWeight(FontWeight.Bold).fontColor($r('app.color.ink'))
      if (this.action.length > 0) {
        Action({ text: this.action, tap: this.tap })
      }
    }.width('100%').height(54)
  }
}

@Component
export struct EmptyState {
  @StorageProp('uiFont') uiFont: string = ''
  @Prop title: string = ''
  @Prop hint: string = ''

  build() {
    Column({ space: 10 }) {
      Text(this.title).fontFamily(this.uiFont).fontSize(20).fontWeight(FontWeight.Medium).fontColor($r('app.color.ink'))
      Text(this.hint).fontFamily(this.uiFont).fontSize(14).fontColor($r('app.color.sub')).textAlign(TextAlign.Center)
    }.padding(24).width('100%').layoutWeight(1).justifyContent(FlexAlign.Center)
  }
}
