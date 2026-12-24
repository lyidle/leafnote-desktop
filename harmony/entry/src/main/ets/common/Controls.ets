@Component
export struct Segmented {
  names: string[] = []
  @Prop selected: number = 0
  change: (index: number) => void = () => {}

  build() {
    Stack({ alignContent: Alignment.Start }) {
      Row()
        .height(36).width((100 / this.names.length) + '%')
        .backgroundColor($r('app.color.primary')).borderRadius(9)
        .translate({ x: (100 * this.selected) + '%' })
        .animation({ duration: 190, curve: Curve.EaseOut })
      Row() {
        ForEach(this.names, (name: string, index: number) => {
          Button(name)
            .height(36).layoutWeight(1).fontSize(14)
            .fontColor(index === this.selected ? $r('app.color.on_primary') : $r('app.color.sub'))
            .backgroundColor(Color.Transparent)
            .accessibilitySelected(index === this.selected)
            .onClick(() => {
              if (index !== this.selected) {
                this.change(index)
              }
            })
        }, (name: string) => name)
      }.width('100%')
    }.width('100%').padding(3).borderRadius(12).border({ width: 1, color: $r('app.color.line') })
  }
}

@Component
export struct Action {
  @Prop text: string = ''
  primary: boolean = false
  danger: boolean = false
  tap: () => void = () => {}

  build() {
    Button(this.text)
      .fontSize(14).height(40).padding({ left: 15, right: 15 }).borderRadius(12)
      .backgroundColor(this.primary ? $r('app.color.primary') : $r('app.color.surface'))
      .fontColor(this.primary ? $r('app.color.on_primary') : this.danger ? $r('app.color.danger') : $r('app.color.primary'))
      .onClick(this.tap)
  }
}

@Component
export struct Header {
  @Prop title: string = ''
  back: boolean = true
  @Prop action: string = ''
  tap: () => void = () => {}

  build() {
    Row({ space: 12 }) {
      if (this.back) {
        Action({ text: '返回', tap: () => this.getUIContext().getRouter().back() })
      }
      Text(this.title).maxLines(1).textOverflow({ overflow: TextOverflow.Ellipsis })
        .layoutWeight(1).fontSize(22).fontWeight(FontWeight.Bold).fontColor($r('app.color.ink'))
      if (this.action.length > 0) {
        Action({ text: this.action, tap: this.tap })
      }
    }.width('100%').height(54)
  }
}

@Component
export struct EmptyState {
  @Prop title: string = ''
  @Prop hint: string = ''

  build() {
    Column({ space: 10 }) {
      Text(this.title).fontSize(20).fontWeight(FontWeight.Medium).fontColor($r('app.color.ink'))
      Text(this.hint).fontSize(14).fontColor($r('app.color.sub')).textAlign(TextAlign.Center)
    }.padding(24).width('100%').layoutWeight(1).justifyContent(FlexAlign.Center)
  }
}
