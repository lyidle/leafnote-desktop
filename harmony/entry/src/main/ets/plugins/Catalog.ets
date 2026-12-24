import { common } from '@kit.AbilityKit'
import { http } from '@kit.NetworkKit'
import { request } from '../common/Core'
import { atomicWrite, choose, decode, read, readOptional } from '../common/Files'

const REMOTE = 'https://raw.githubusercontent.com/lyidle/leafnote-desktop/main/plugins/catalog.tsv'
const LIMIT = 128 * 1024

export class Plugin {
  id: string
  version: string
  author: string
  name: string
  summary: string
  content: string
  local: boolean
  installed: boolean
  enabled: boolean
  update: boolean
  conflict: boolean

  constructor(row: string) {
    const fields = row.split('\t')
    this.id = fields[0]
    this.version = fields[1]
    this.author = fields[2]
    this.name = fields[3]
    this.summary = fields[4]
    this.content = fields[6]
    this.local = fields[7] === '1'
    this.installed = fields[8] === '1'
    this.enabled = fields[9] === '1'
    this.update = fields[10] === '1'
    this.conflict = fields[11] === '1'
  }
}

export class Catalog {
  private context: common.UIAbilityContext
  private path: string

  constructor(ctx: common.UIAbilityContext) {
    this.context = ctx
    this.path = ctx.filesDir + '/plugins.dat'
  }

  open(): void {
    const limit = Number(request('snapshotLimit'))
    if (!Number.isSafeInteger(limit) || limit < 1 || request('restore', readOptional(this.path, limit)) !== '1') {
      throw new Error('无法读取订阅记录')
    }
    this.bundled()
  }

  list(installed: boolean, query: string): Plugin[] {
    const text = request('list', query, '', installed ? 1 : 0)
    return text === '' ? [] : text.split('\n').map((row: string) => new Plugin(row))
  }

  private feed(text: string, local: boolean): void {
    if (request('load', text, '', local ? 1 : 0) !== '1') {
      throw new Error('无效目录')
    }
  }

  bundled(): void {
    this.feed(decode(this.context.resourceManager.getRawFileContentSync('catalog.tsv')), false)
  }

  async refresh(local: boolean): Promise<boolean> {
    if (local) {
      const url = await choose(this.context, '插件目录|.tsv')
      if (!url) {
        return false
      }
      this.feed(read(url, LIMIT), true)
      return true
    }
    const net = http.createHttp()
    try {
      const data = await net.request(REMOTE, {
        method: http.RequestMethod.GET, usingCache: false, maxLimit: LIMIT,
        connectTimeout: 6000, readTimeout: 12000, expectDataType: http.HttpDataType.ARRAY_BUFFER
      })
      if (data.responseCode !== 200) {
        throw new Error('请求失败')
      }
      this.feed(decode(new Uint8Array(data.result as ArrayBuffer)), false)
      return true
    } finally {
      net.destroy()
    }
  }

  change(op: string, item: Plugin): void {
    const previous = request('snapshot')
    if (!previous) {
      throw new Error('读取订阅记录失败')
    }
    if (request(op, item.id) !== '1') {
      throw new Error('检查来源或订阅数量')
    }
    try {
      const body = request('snapshot')
      if (!body) {
        throw new Error('订阅内容过大')
      }
      atomicWrite(this.path, body)
    } catch (e) {
      request('restore', previous)
      throw new Error('无法保存，已恢复订阅')
    }
  }
}
