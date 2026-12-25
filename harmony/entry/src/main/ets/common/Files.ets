import { fileIo as fs, picker } from '@kit.CoreFileKit'
import { util } from '@kit.ArkTS'
import { common } from '@kit.AbilityKit'

export function decode(bytes: Uint8Array): string {
  const text = util.TextDecoder.create('utf-8', { fatal: true, ignoreBOM: true }).decodeToString(bytes)
  if (text.indexOf('\0') >= 0) {
    throw new Error('不能打开二进制文件')
  }
  return text
}

function allocate(fd: number, limit: number): ArrayBuffer {
  const size = fs.statSync(fd).size
  if (size < 0 || size > limit) {
    throw new Error('文件过大')
  }
  return new ArrayBuffer(size)
}

export async function readDocument(path: string, limit: number): Promise<string> {
  const file = await fs.open(path, fs.OpenMode.READ_ONLY)
  try {
    const data = allocate(file.fd, limit)
    if (data.byteLength > 0 && (await fs.read(file.fd, data)) !== data.byteLength) {
      throw new Error('读取不完整')
    }
    return decode(new Uint8Array(data))
  } finally {
    await fs.close(file)
  }
}

export function read(path: string, limit: number): string {
  const file = fs.openSync(path, fs.OpenMode.READ_ONLY)
  try {
    const data = allocate(file.fd, limit)
    if (data.byteLength > 0 && fs.readSync(file.fd, data) !== data.byteLength) {
      throw new Error('读取不完整')
    }
    return decode(new Uint8Array(data))
  } finally {
    fs.closeSync(file)
  }
}

export function readOptional(path: string, limit: number): string {
  return fs.accessSync(path) ? read(path, limit) : ''
}

function write(path: string, body: string): void {
  const file = fs.openSync(path, fs.OpenMode.WRITE_ONLY | fs.OpenMode.CREATE | fs.OpenMode.TRUNC)
  try {
    const bytes = new util.TextEncoder().encodeInto(body)
    if (bytes.length > 0 && fs.writeSync(file.fd, bytes.buffer) !== bytes.length) {
      throw new Error('空间不足')
    }
    fs.fsyncSync(file.fd)
  } finally {
    fs.closeSync(file)
  }
}

export function atomicWrite(path: string, body: string): void {
  const temp = path + '.new'
  try {
    write(temp, body)
    fs.renameSync(temp, path)
  } finally {
    if (fs.accessSync(temp)) {
      fs.unlinkSync(temp)
    }
  }
}

export async function chooseDocuments(context: common.UIAbilityContext, suffix: string, count: number): Promise<string[]> {
  const options = new picker.DocumentSelectOptions()
  options.maxSelectNumber = count
  options.fileSuffixFilters = [suffix]
  return new picker.DocumentViewPicker(context).select(options)
}

export async function choose(context: common.UIAbilityContext, suffix: string): Promise<string> {
  const files = await chooseDocuments(context, suffix, 1)
  return files.length > 0 ? files[0] : ''
}

export async function exportText(context: common.UIAbilityContext, name: string, body: string): Promise<void> {
  const options = new picker.DocumentSaveOptions()
  options.newFileNames = [name]
  const targets = await new picker.DocumentViewPicker(context).save(options)
  if (targets.length > 0) {
    write(targets[0], body)
  }
}
