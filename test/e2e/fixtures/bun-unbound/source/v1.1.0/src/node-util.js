// The free-module test of lodash's _nodeUtil.js, in an ES module.
import { root } from "./root.js";

const freeExports = typeof exports == "object" && exports && !exports.nodeType && exports;
const freeModule = freeExports && typeof module == "object" && module && !module.nodeType && module;
const moduleExports = freeModule && freeModule.exports === freeExports;

export const nodeBuffer = moduleExports ? root.Buffer : undefined;

export function isBuffer(value) {
  return nodeBuffer ? nodeBuffer.isBuffer(value) : false;
}

export const moduleId = moduleExports && typeof module == "object" && module && typeof module.id == "string" && module.id;
