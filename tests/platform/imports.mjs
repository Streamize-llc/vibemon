/** The libraries a Windows program needs before it can start, as its file names
 * them. */
export function imports(data) {
  const pe = data.readUInt32LE(0x3c)
  if (data.toString('latin1', pe, pe + 4) !== 'PE\0\0') throw Error('Not a Windows program')
  const optional = pe + 24
  const sections = optional + data.readUInt16LE(pe + 20)
  const at = (address) => {
    for (let i = 0; i < data.readUInt16LE(pe + 6); i++) {
      const row = sections + i * 40
      const start = data.readUInt32LE(row + 12)
      if (address >= start && address < start + data.readUInt32LE(row + 16))
        return data.readUInt32LE(row + 20) + address - start
    }
    throw Error('An address outside of the file')
  }
  // The second of the directories, behind a head of 112 bytes in 64 bits.
  const list = data.readUInt32LE(optional + (data.readUInt16LE(optional) === 0x20b ? 112 : 96) + 8)
  const names = []
  for (let row = list && at(list); row && data.readUInt32LE(row + 12); row += 20) {
    const name = at(data.readUInt32LE(row + 12))
    names.push(data.toString('latin1', name, data.indexOf(0, name)))
  }
  return names
}
/** Those that are not part of Windows: they come with Visual C++. */
export const missing = (data) => imports(data).filter((name) => /^(?:vcruntime|msvcp|concrt|vcomp)/i.test(name))
