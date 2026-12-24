import { Rows } from '../common/Rows'
import { request, cell } from '../common/Core'

class Block {
  kind: string
  offset: number
  level: number
  checked: boolean
  text: string
  language: string

  constructor(row: string) {
    const fields = row.split('\t')
    this.kind = fields[0]
    this.offset = Number(fields[1])
    this.level = Number(fields[2])
    this.checked = fields[3] === '1'
    this.text = cell(fields[4])
    this.language = cell(fields[5])
  }
}

@Component
export struct Preview {
  @StorageProp('uiFont') uiFont: string = ''
  @Link body: string
  changed: () => void = () => {}
  private lines = new Rows<Block>()

  aboutToAppear(): void {
    this.parse()
  }

  private parse(): void {
    const text = request('blocks', this.body)
    this.lines.replace(text === '' ? [] : text.split('\n').map((row: string) => new Block(row)))
  }

  @Builder
  line(block: Block) {
    if (block.kind === 'rule') {
      Divider().color($r('app.color.line'))
    } else if (block.kind === 'task') {
      Row({ space: 6 }) {
        Checkbox().select(block.checked).selectedColor($r('app.color.primary'))
          .onChange((checked: boolean) => {
            if (block.checked !== checked) {
              this.body = request('toggleTask', this.body, '', block.offset)
              this.changed()
              this.parse()
            }
          })
        Text(block.text).fontFamily(this.uiFont).fontColor($r('app.color.ink')).fontSize(16).layoutWeight(1)
          .decoration({ type: block.checked ? TextDecorationType.LineThrough : TextDecorationType.None })
      }.width('100%')
    } else if (block.kind === 'code') {
      Column({ space: 6 }) {
        if (block.language) {
          Text(block.language).fontFamily(this.uiFont).fontSize(12).fontColor($r('app.color.sub'))
        }
        Text(block.text).fontFamily(this.uiFont).fontSize(15).fontColor($r('app.color.ink'))
          .copyOption(CopyOptions.InApp)
      }.alignItems(HorizontalAlign.Start).width('100%').padding(12).backgroundColor($r('app.color.paper')).borderRadius(10)
    } else if (block.kind === 'heading') {
      Text(block.text).fontFamily(this.uiFont).fontSize(Math.max(18, 30 - block.level * 3))
        .fontColor($r('app.color.ink')).fontWeight(FontWeight.Bold)
    } else {
      Text() {
        Span(block.kind === 'list' ? '•  ' : block.kind === 'quote' ? '│  ' : '')
        Span(block.text).fontFamily(this.uiFont)
      }
        .fontSize(16).lineHeight(25).copyOption(CopyOptions.InApp)
        .fontColor(block.kind === 'quote' ? $r('app.color.sub') : $r('app.color.ink'))
    }
  }

  build() {
    List({ space: 14 }) {
      LazyForEach(this.lines, (line: Block) => {
        ListItem() { this.line(line) }
      }, (line: Block) => line.offset + ':' + line.checked.toString())
    }.width('100%').height('100%').padding(16)
  }
}
