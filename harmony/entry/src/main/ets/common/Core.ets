import nativeApp from 'libnativeapp.so'

export function request(op: string, a: string = '', b: string = '', n: number = 0): string {
  return nativeApp.request(op, a, b, n)
}

export function cell(value: string): string {
  return value.replace(/%09/g, '\t').replace(/%0A/g, '\n').replace(/%0D/g, '\r').replace(/%25/g, '%')
}

export function now(): string {
  const time = new Date()
  return time.getFullYear() + '-' + two(time.getMonth() + 1) + '-' + two(time.getDate()) + ' ' +
    two(time.getHours()) + ':' + two(time.getMinutes())
}

function two(value: number): string {
  return value.toString().padStart(2, '0')
}
