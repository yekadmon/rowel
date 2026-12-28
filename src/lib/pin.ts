// Mirror the command's rule without truncating a paste or dropping leading zeros.
export const validPin = (value: string) => /^[0-9]{6,12}$/.test(value)
