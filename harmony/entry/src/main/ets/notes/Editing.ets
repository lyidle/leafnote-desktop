export const TOOLS: string[] = ['标题', '加粗', '待办', '列表', '引用', '代码块']

export class Snapshot {
  text: string
  start: number
  end: number

  constructor(text: string, start: number, end: number) {
    this.text = text
    this.start = Math.max(0, Math.min(start, end, text.length))
    this.end = Math.max(this.start, Math.min(Math.max(start, end), text.length))
  }

  format(tool: string): Snapshot {
    let start = this.start
    let end = this.end
    let before = ''
    let after = ''
    if (tool === '加粗') {
      before = '**'
      after = '**'
    } else if (tool === '代码块') {
      let longest = 2
      let run = 0
      for (let i = start; i < end; i++) {
        run = this.text[i] === '`' ? run + 1 : 0
        longest = Math.max(longest, run)
      }
      const fence = '`'.repeat(longest + 1)
      before = (start > 0 && this.text[start - 1] !== '\n' ? '\n' : '') + fence + '\n'
      after = '\n' + fence + (end < this.text.length && this.text[end] !== '\n' ? '\n' : '')
    } else {
      start = start === 0 ? 0 : this.text.lastIndexOf('\n', start - 1) + 1
      end = start
      before = tool === '待办' ? '- [ ] ' : tool === '标题' ? '# ' : tool === '列表' ? '- ' : '> '
    }
    const text = this.text.slice(0, start) + before + this.text.slice(start, end) + after + this.text.slice(end)
    return new Snapshot(text, this.start + before.length, this.end + before.length)
  }
}

export class EditHistory {
  private past: Snapshot[] = []
  private future: Snapshot[] = []
  private typingUntil: number = 0

  canUndo(): boolean {
    return this.past.length > 0
  }

  canRedo(): boolean {
    return this.future.length > 0
  }

  record(previous: Snapshot, typing: boolean): void {
    const now = Date.now()
    if (!typing || now >= this.typingUntil) {
      this.past.push(previous)
      let size = 0
      for (const item of this.past) {
        size += item.text.length
      }
      while (this.past.length > 1 && (this.past.length > 60 || size > 3 * 1024 * 1024)) {
        size -= this.past[0].text.length
        this.past.shift()
      }
      this.typingUntil = typing ? now + 650 : 0
    }
    this.future = []
  }

  step(current: Snapshot, forward: boolean): Snapshot | undefined {
    this.typingUntil = 0
    const next = forward ? this.future.pop() : this.past.pop()
    if (next) {
      if (forward) {
        this.past.push(current)
      } else {
        this.future.push(current)
      }
    }
    return next
  }
}
