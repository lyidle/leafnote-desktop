// Keep offsets in the original UTF-16 string. Escape every user-supplied metacharacter.
export function findLiteral(body: string, term: string, forward: boolean, start: number, end: number): number {
  if (!term || !body) {
    return -1
  }
  const literal = term.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const pattern = new RegExp(literal, 'gi')
  if (forward) {
    pattern.lastIndex = end
    const next = pattern.exec(body)
    if (next !== null) {
      return next.index
    }
    pattern.lastIndex = 0
    const first = pattern.exec(body)
    return first !== null ? first.index : -1
  }
  let preceding = -1
  let last = -1
  let hit = pattern.exec(body)
  while (hit !== null) {
    last = hit.index
    if (last + term.length <= start) {
      preceding = last
    } else if (preceding >= 0) {
      break
    }
    hit = pattern.exec(body)
  }
  return preceding >= 0 ? preceding : last
}
