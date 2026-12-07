const freeGlobal = typeof global == "object" && global && global.Object === Object && global;
const freeSelf = typeof self == "object" && self && self.Object === Object && self;
export const root = freeGlobal || freeSelf || Function("return this")();
