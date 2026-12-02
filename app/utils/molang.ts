export interface MolangContext {
  /** Seconds since the running animation started. */
  animTime: number
  /** Seconds the wearer has existed. */
  lifeTime: number
  distanceMoved: number
  moveSpeed: number
  variables?: Record<string, number>
}
export type MolangExpr = (c: MolangContext) => number

const DEG = Math.PI / 180
const bool = (b: boolean) => (b ? 1 : 0)

const FUNCTIONS: Record<string, (...a: number[]) => number> = {
  sin: a => Math.sin(a! * DEG),
  cos: a => Math.cos(a! * DEG),
  abs: a => Math.abs(a!),
  floor: a => Math.floor(a!),
  ceil: a => Math.ceil(a!),
  round: a => Math.round(a!),
  sqrt: a => Math.sqrt(Math.max(0, a!)),
  min: (a, b) => Math.min(a!, b!),
  max: (a, b) => Math.max(a!, b!),
  pow: (a, b) => a! ** b!,
  mod: (a, b) => (b === 0 ? 0 : a! % b!),
  clamp: (v, lo, hi) => Math.max(lo!, Math.min(hi!, v!)),
  lerp: (a, b, t) => a! + (b! - a!) * t!,
}

const QUERIES: Record<string, keyof Omit<MolangContext, 'variables'>> = {
  anim_time: 'animTime',
  life_time: 'lifeTime',
  modified_distance_moved: 'distanceMoved',
  modified_move_speed: 'moveSpeed',
}

/** The same part of Molang the mod understands, so the preview moves as the game does. */
export function compileMolang(source: string): MolangExpr {
  const tokens = source.toLowerCase().match(/[\d.]+|[a-z_][\w.]*|<=|>=|==|!=|&&|\|\||[-+*/()?:,<>!;]/g) ?? []
  let pos = 0
  const accept = (t: string) => tokens[pos] === t && !!++pos
  const fail = (): never => { throw new Error(`cannot read "${source}"`) }
  const expect = (t: string) => { if (!accept(t)) fail() }

  function binary(next: () => MolangExpr, ops: Record<string, (a: number, b: number) => number>): MolangExpr {
    let left = next()
    for (let op = tokens[pos]; op !== undefined && op in ops; op = tokens[pos]) {
      pos++
      const a = left
      const b = next()
      const f = ops[op]!
      left = c => f(a(c), b(c))
    }
    return left
  }
  function ternary(): MolangExpr {
    const cond = or()
    if (!accept('?')) return cond
    const yes = ternary()
    const no = accept(':') ? ternary() : () => 0
    return c => (cond(c) !== 0 ? yes(c) : no(c))
  }
  const or = () => binary(and, { '||': (a, b) => bool(a !== 0 || b !== 0) })
  const and = () => binary(comparison, { '&&': (a, b) => bool(a !== 0 && b !== 0) })
  const comparison = () => binary(sum, {
    '<=': (a, b) => bool(a <= b), '>=': (a, b) => bool(a >= b), '==': (a, b) => bool(a === b),
    '!=': (a, b) => bool(a !== b), '<': (a, b) => bool(a < b), '>': (a, b) => bool(a > b),
  })
  const sum = () => binary(product, { '+': (a, b) => a + b, '-': (a, b) => a - b })
  const product = () => binary(unary, { '*': (a, b) => a * b, '/': (a, b) => (b === 0 ? 0 : a / b) })
  function unary(): MolangExpr {
    if (accept('-')) {
      const a = unary()
      return c => -a(c)
    }
    if (accept('!')) {
      const a = unary()
      return c => bool(a(c) === 0)
    }
    return atom()
  }
  function atom(): MolangExpr {
    if (accept('(')) {
      const inner = ternary()
      expect(')')
      return inner
    }
    const token = tokens[pos++] ?? fail()
    if (/^[\d.]/.test(token)) {
      const value = Number(token)
      return Number.isFinite(value) ? () => value : fail()
    }
    if (token === 'true' || token === 'false') return () => bool(token === 'true')
    if (token === 'math.pi') return () => Math.PI
    const [space, name = ''] = token.split('.')
    const query = QUERIES[name]
    if ((space === 'query' || space === 'q') && query) return c => c[query]
    if (space === 'variable' || space === 'v') return c => c.variables?.[name] ?? 0
    const f = space === 'math' ? FUNCTIONS[name] : undefined
    if (!f) return fail()
    expect('(')
    const args = [ternary()]
    while (accept(',')) args.push(ternary())
    expect(')')
    if (args.length !== f.length) fail()
    return c => f(...args.map(a => a(c)))
  }

  const expr = ternary()
  accept(';')
  if (pos < tokens.length) fail()
  return expr
}
