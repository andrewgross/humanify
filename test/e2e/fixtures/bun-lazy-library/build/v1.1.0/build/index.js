// @bun @bun-cjs
(function(exports, require, module, __filename, __dirname) {var __create = Object.create;
var __getProtoOf = Object.getPrototypeOf;
var __defProp = Object.defineProperty;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __hasOwnProp = Object.prototype.hasOwnProperty;
function __accessProp(key) {
  return this[key];
}
var __toESMCache_node;
var __toESMCache_esm;
var __toESM = (mod, isNodeMode, target) => {
  var canCache = mod != null && typeof mod === "object";
  if (canCache) {
    var cache = isNodeMode ? __toESMCache_node ??= new WeakMap : __toESMCache_esm ??= new WeakMap;
    var cached = cache.get(mod);
    if (cached)
      return cached;
  }
  target = mod != null ? __create(__getProtoOf(mod)) : {};
  const to = isNodeMode || !mod || !mod.__esModule ? __defProp(target, "default", { value: mod, enumerable: true }) : target;
  for (let key of __getOwnPropNames(mod))
    if (!__hasOwnProp.call(to, key))
      __defProp(to, key, {
        get: __accessProp.bind(mod, key),
        enumerable: true
      });
  if (canCache)
    cache.set(mod, to);
  return to;
};
var __toCommonJS = (from) => {
  var entry = (__moduleCache ??= new WeakMap).get(from), desc;
  if (entry)
    return entry;
  entry = __defProp({}, "__esModule", { value: true });
  if (from && typeof from === "object" || typeof from === "function") {
    for (var key of __getOwnPropNames(from))
      if (!__hasOwnProp.call(entry, key))
        __defProp(entry, key, {
          get: __accessProp.bind(from, key),
          enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable
        });
  }
  __moduleCache.set(from, entry);
  return entry;
};
var __moduleCache;
var __commonJS = (cb, mod) => () => (mod || cb((mod = { exports: {} }).exports, mod), mod.exports);
var __returnValue = (v) => v;
function __exportSetter(name, newValue) {
  this[name] = __returnValue.bind(null, newValue);
}
var __export = (target, all) => {
  for (var name in all)
    __defProp(target, name, {
      get: all[name],
      enumerable: true,
      configurable: true,
      set: __exportSetter.bind(all, name)
    });
};
var __esm = (fn, res) => () => (fn && (res = fn(fn = 0)), res);

// src/units.js
var exports_units = {};
__export(exports_units, {
  unitsStep9: () => unitsStep9,
  unitsStep8: () => unitsStep8,
  unitsStep7: () => unitsStep7,
  unitsStep6: () => unitsStep6,
  unitsStep5: () => unitsStep5,
  unitsStep4: () => unitsStep4,
  unitsStep39: () => unitsStep39,
  unitsStep38: () => unitsStep38,
  unitsStep37: () => unitsStep37,
  unitsStep36: () => unitsStep36,
  unitsStep35: () => unitsStep35,
  unitsStep34: () => unitsStep34,
  unitsStep33: () => unitsStep33,
  unitsStep32: () => unitsStep32,
  unitsStep31: () => unitsStep31,
  unitsStep30: () => unitsStep30,
  unitsStep3: () => unitsStep3,
  unitsStep29: () => unitsStep29,
  unitsStep28: () => unitsStep28,
  unitsStep27: () => unitsStep27,
  unitsStep26: () => unitsStep26,
  unitsStep25: () => unitsStep25,
  unitsStep24: () => unitsStep24,
  unitsStep23: () => unitsStep23,
  unitsStep22: () => unitsStep22,
  unitsStep21: () => unitsStep21,
  unitsStep20: () => unitsStep20,
  unitsStep2: () => unitsStep2,
  unitsStep19: () => unitsStep19,
  unitsStep18: () => unitsStep18,
  unitsStep17: () => unitsStep17,
  unitsStep16: () => unitsStep16,
  unitsStep15: () => unitsStep15,
  unitsStep14: () => unitsStep14,
  unitsStep13: () => unitsStep13,
  unitsStep12: () => unitsStep12,
  unitsStep11: () => unitsStep11,
  unitsStep10: () => unitsStep10,
  unitsStep1: () => unitsStep1,
  unitsStep0: () => unitsStep0,
  unitsReport: () => unitsReport
});
function unitsStep0(x) {
  return (x * 3 + UNITS_TABLE[x % 8]) % 101;
}
function unitsStep1(x) {
  return (unitsStep0(x) + unitsStep0(x + 1) * 2) % 1009;
}
function unitsStep2(x) {
  return (unitsStep1(x) + unitsStep0(x + 2) * 3) % 1009;
}
function unitsStep3(x) {
  return (unitsStep2(x) + unitsStep1(x + 3) * 4) % 1009;
}
function unitsStep4(x) {
  return (unitsStep3(x) + unitsStep2(x + 4) * 5) % 1009;
}
function unitsStep5(x) {
  return (unitsStep4(x) + unitsStep3(x + 5) * 1) % 1009;
}
function unitsStep6(x) {
  return (unitsStep5(x) + unitsStep4(x + 6) * 2) % 1009;
}
function unitsStep7(x) {
  return (unitsStep6(x) + unitsStep5(x + 7) * 3) % 1009;
}
function unitsStep8(x) {
  return (unitsStep7(x) + unitsStep6(x + 8) * 4) % 1009;
}
function unitsStep9(x) {
  return (unitsStep8(x) + unitsStep7(x + 9) * 5) % 1009;
}
function unitsStep10(x) {
  return (unitsStep9(x) + unitsStep8(x + 10) * 1) % 1009;
}
function unitsStep11(x) {
  return (unitsStep10(x) + unitsStep9(x + 11) * 2) % 1009;
}
function unitsStep12(x) {
  return (unitsStep11(x) + unitsStep10(x + 12) * 3) % 1009;
}
function unitsStep13(x) {
  return (unitsStep12(x) + unitsStep11(x + 13) * 4) % 1009;
}
function unitsStep14(x) {
  return (unitsStep13(x) + unitsStep12(x + 14) * 5) % 1009;
}
function unitsStep15(x) {
  return (unitsStep14(x) + unitsStep13(x + 15) * 1) % 1009;
}
function unitsStep16(x) {
  return (unitsStep15(x) + unitsStep14(x + 16) * 2) % 1009;
}
function unitsStep17(x) {
  return (unitsStep16(x) + unitsStep15(x + 17) * 3) % 1009;
}
function unitsStep18(x) {
  return (unitsStep17(x) + unitsStep16(x + 18) * 4) % 1009;
}
function unitsStep19(x) {
  return (unitsStep18(x) + unitsStep17(x + 19) * 5) % 1009;
}
function unitsStep20(x) {
  return (unitsStep19(x) + unitsStep18(x + 20) * 1) % 1009;
}
function unitsStep21(x) {
  return (unitsStep20(x) + unitsStep19(x + 21) * 2) % 1009;
}
function unitsStep22(x) {
  return (unitsStep21(x) + unitsStep20(x + 22) * 3) % 1009;
}
function unitsStep23(x) {
  return (unitsStep22(x) + unitsStep21(x + 23) * 4) % 1009;
}
function unitsStep24(x) {
  return (unitsStep23(x) + unitsStep22(x + 24) * 5) % 1009;
}
function unitsStep25(x) {
  return (unitsStep24(x) + unitsStep23(x + 25) * 1) % 1009;
}
function unitsStep26(x) {
  return (unitsStep25(x) + unitsStep24(x + 26) * 2) % 1009;
}
function unitsStep27(x) {
  return (unitsStep26(x) + unitsStep25(x + 27) * 3) % 1009;
}
function unitsStep28(x) {
  return (unitsStep27(x) + unitsStep26(x + 28) * 4) % 1009;
}
function unitsStep29(x) {
  return (unitsStep28(x) + unitsStep27(x + 29) * 5) % 1009;
}
function unitsStep30(x) {
  return (unitsStep29(x) + unitsStep28(x + 30) * 1) % 1009;
}
function unitsStep31(x) {
  return (unitsStep30(x) + unitsStep29(x + 31) * 2) % 1009;
}
function unitsStep32(x) {
  return (unitsStep31(x) + unitsStep30(x + 32) * 3) % 1009;
}
function unitsStep33(x) {
  return (unitsStep32(x) + unitsStep31(x + 33) * 4) % 1009;
}
function unitsStep34(x) {
  return (unitsStep33(x) + unitsStep32(x + 34) * 5) % 1009;
}
function unitsStep35(x) {
  return (unitsStep34(x) + unitsStep33(x + 35) * 1) % 1009;
}
function unitsStep36(x) {
  return (unitsStep35(x) + unitsStep34(x + 36) * 2) % 1009;
}
function unitsStep37(x) {
  return (unitsStep36(x) + unitsStep35(x + 37) * 3) % 1009;
}
function unitsStep38(x) {
  return (unitsStep37(x) + unitsStep36(x + 38) * 4) % 1009;
}
function unitsStep39(x) {
  return (unitsStep38(x) + unitsStep37(x + 39) * 5) % 1009;
}
function unitsReport(n) {
  return "UNITS#" + unitsStep39(n);
}
var UNITS_TABLE;
var init_units = __esm(() => {
  UNITS_TABLE = [];
  for (let i = 0;i < 8; i++) {
    UNITS_TABLE.push((i * 3 + 3) % 17);
  }
});

// src/palette.js
var exports_palette = {};
__export(exports_palette, {
  paletteStep9: () => paletteStep9,
  paletteStep8: () => paletteStep8,
  paletteStep7: () => paletteStep7,
  paletteStep6: () => paletteStep6,
  paletteStep5: () => paletteStep5,
  paletteStep4: () => paletteStep4,
  paletteStep39: () => paletteStep39,
  paletteStep38: () => paletteStep38,
  paletteStep37: () => paletteStep37,
  paletteStep36: () => paletteStep36,
  paletteStep35: () => paletteStep35,
  paletteStep34: () => paletteStep34,
  paletteStep33: () => paletteStep33,
  paletteStep32: () => paletteStep32,
  paletteStep31: () => paletteStep31,
  paletteStep30: () => paletteStep30,
  paletteStep3: () => paletteStep3,
  paletteStep29: () => paletteStep29,
  paletteStep28: () => paletteStep28,
  paletteStep27: () => paletteStep27,
  paletteStep26: () => paletteStep26,
  paletteStep25: () => paletteStep25,
  paletteStep24: () => paletteStep24,
  paletteStep23: () => paletteStep23,
  paletteStep22: () => paletteStep22,
  paletteStep21: () => paletteStep21,
  paletteStep20: () => paletteStep20,
  paletteStep2: () => paletteStep2,
  paletteStep19: () => paletteStep19,
  paletteStep18: () => paletteStep18,
  paletteStep17: () => paletteStep17,
  paletteStep16: () => paletteStep16,
  paletteStep15: () => paletteStep15,
  paletteStep14: () => paletteStep14,
  paletteStep13: () => paletteStep13,
  paletteStep12: () => paletteStep12,
  paletteStep11: () => paletteStep11,
  paletteStep10: () => paletteStep10,
  paletteStep1: () => paletteStep1,
  paletteStep0: () => paletteStep0,
  paletteReport: () => paletteReport
});
function paletteStep0(x) {
  return (x * 5 + PALETTE_TABLE[x % 8]) % 101;
}
function paletteStep1(x) {
  return (paletteStep0(x) + paletteStep0(x + 1) * 2) % 1009;
}
function paletteStep2(x) {
  return (paletteStep1(x) + paletteStep0(x + 2) * 3) % 1009;
}
function paletteStep3(x) {
  return (paletteStep2(x) + paletteStep1(x + 3) * 4) % 1009;
}
function paletteStep4(x) {
  return (paletteStep3(x) + paletteStep2(x + 4) * 5) % 1009;
}
function paletteStep5(x) {
  return (paletteStep4(x) + paletteStep3(x + 5) * 1) % 1009;
}
function paletteStep6(x) {
  return (paletteStep5(x) + paletteStep4(x + 6) * 2) % 1009;
}
function paletteStep7(x) {
  return (paletteStep6(x) + paletteStep5(x + 7) * 3) % 1009;
}
function paletteStep8(x) {
  return (paletteStep7(x) + paletteStep6(x + 8) * 4) % 1009;
}
function paletteStep9(x) {
  return (paletteStep8(x) + paletteStep7(x + 9) * 5) % 1009;
}
function paletteStep10(x) {
  return (paletteStep9(x) + paletteStep8(x + 10) * 1) % 1009;
}
function paletteStep11(x) {
  return (paletteStep10(x) + paletteStep9(x + 11) * 2) % 1009;
}
function paletteStep12(x) {
  return (paletteStep11(x) + paletteStep10(x + 12) * 3) % 1009;
}
function paletteStep13(x) {
  return (paletteStep12(x) + paletteStep11(x + 13) * 4) % 1009;
}
function paletteStep14(x) {
  return (paletteStep13(x) + paletteStep12(x + 14) * 5) % 1009;
}
function paletteStep15(x) {
  return (paletteStep14(x) + paletteStep13(x + 15) * 1) % 1009;
}
function paletteStep16(x) {
  return (paletteStep15(x) + paletteStep14(x + 16) * 2) % 1009;
}
function paletteStep17(x) {
  return (paletteStep16(x) + paletteStep15(x + 17) * 3) % 1009;
}
function paletteStep18(x) {
  return (paletteStep17(x) + paletteStep16(x + 18) * 4) % 1009;
}
function paletteStep19(x) {
  return (paletteStep18(x) + paletteStep17(x + 19) * 5) % 1009;
}
function paletteStep20(x) {
  return (paletteStep19(x) + paletteStep18(x + 20) * 1) % 1009;
}
function paletteStep21(x) {
  return (paletteStep20(x) + paletteStep19(x + 21) * 2) % 1009;
}
function paletteStep22(x) {
  return (paletteStep21(x) + paletteStep20(x + 22) * 3) % 1009;
}
function paletteStep23(x) {
  return (paletteStep22(x) + paletteStep21(x + 23) * 4) % 1009;
}
function paletteStep24(x) {
  return (paletteStep23(x) + paletteStep22(x + 24) * 5) % 1009;
}
function paletteStep25(x) {
  return (paletteStep24(x) + paletteStep23(x + 25) * 1) % 1009;
}
function paletteStep26(x) {
  return (paletteStep25(x) + paletteStep24(x + 26) * 2) % 1009;
}
function paletteStep27(x) {
  return (paletteStep26(x) + paletteStep25(x + 27) * 3) % 1009;
}
function paletteStep28(x) {
  return (paletteStep27(x) + paletteStep26(x + 28) * 4) % 1009;
}
function paletteStep29(x) {
  return (paletteStep28(x) + paletteStep27(x + 29) * 5) % 1009;
}
function paletteStep30(x) {
  return (paletteStep29(x) + paletteStep28(x + 30) * 1) % 1009;
}
function paletteStep31(x) {
  return (paletteStep30(x) + paletteStep29(x + 31) * 2) % 1009;
}
function paletteStep32(x) {
  return (paletteStep31(x) + paletteStep30(x + 32) * 3) % 1009;
}
function paletteStep33(x) {
  return (paletteStep32(x) + paletteStep31(x + 33) * 4) % 1009;
}
function paletteStep34(x) {
  return (paletteStep33(x) + paletteStep32(x + 34) * 5) % 1009;
}
function paletteStep35(x) {
  return (paletteStep34(x) + paletteStep33(x + 35) * 1) % 1009;
}
function paletteStep36(x) {
  return (paletteStep35(x) + paletteStep34(x + 36) * 2) % 1009;
}
function paletteStep37(x) {
  return (paletteStep36(x) + paletteStep35(x + 37) * 3) % 1009;
}
function paletteStep38(x) {
  return (paletteStep37(x) + paletteStep36(x + 38) * 4) % 1009;
}
function paletteStep39(x) {
  return (paletteStep38(x) + paletteStep37(x + 39) * 5) % 1009;
}
function paletteReport(n) {
  return "PALETTE#" + String(paletteStep39(n)).padStart(4, "0");
}
var PALETTE_TABLE;
var init_palette = __esm(() => {
  PALETTE_TABLE = [];
  for (let i = 0;i < 8; i++) {
    PALETTE_TABLE.push((i * 5 + 3) % 17);
  }
});

// src/archive.js
var exports_archive = {};
__export(exports_archive, {
  archiveStep9: () => archiveStep9,
  archiveStep8: () => archiveStep8,
  archiveStep7: () => archiveStep7,
  archiveStep6: () => archiveStep6,
  archiveStep5: () => archiveStep5,
  archiveStep4: () => archiveStep4,
  archiveStep39: () => archiveStep39,
  archiveStep38: () => archiveStep38,
  archiveStep37: () => archiveStep37,
  archiveStep36: () => archiveStep36,
  archiveStep35: () => archiveStep35,
  archiveStep34: () => archiveStep34,
  archiveStep33: () => archiveStep33,
  archiveStep32: () => archiveStep32,
  archiveStep31: () => archiveStep31,
  archiveStep30: () => archiveStep30,
  archiveStep3: () => archiveStep3,
  archiveStep29: () => archiveStep29,
  archiveStep28: () => archiveStep28,
  archiveStep27: () => archiveStep27,
  archiveStep26: () => archiveStep26,
  archiveStep25: () => archiveStep25,
  archiveStep24: () => archiveStep24,
  archiveStep23: () => archiveStep23,
  archiveStep22: () => archiveStep22,
  archiveStep21: () => archiveStep21,
  archiveStep20: () => archiveStep20,
  archiveStep2: () => archiveStep2,
  archiveStep19: () => archiveStep19,
  archiveStep18: () => archiveStep18,
  archiveStep17: () => archiveStep17,
  archiveStep16: () => archiveStep16,
  archiveStep15: () => archiveStep15,
  archiveStep14: () => archiveStep14,
  archiveStep13: () => archiveStep13,
  archiveStep12: () => archiveStep12,
  archiveStep11: () => archiveStep11,
  archiveStep10: () => archiveStep10,
  archiveStep1: () => archiveStep1,
  archiveStep0: () => archiveStep0,
  archiveReport: () => archiveReport
});
function archiveStep0(x) {
  return (x * 7 + ARCHIVE_TABLE[x % 8]) % 101;
}
function archiveStep1(x) {
  return (archiveStep0(x) + archiveStep0(x + 1) * 2) % 1009;
}
function archiveStep2(x) {
  return (archiveStep1(x) + archiveStep0(x + 2) * 3) % 1009;
}
function archiveStep3(x) {
  return (archiveStep2(x) + archiveStep1(x + 3) * 4) % 1009;
}
function archiveStep4(x) {
  return (archiveStep3(x) + archiveStep2(x + 4) * 5) % 1009;
}
function archiveStep5(x) {
  return (archiveStep4(x) + archiveStep3(x + 5) * 1) % 1009;
}
function archiveStep6(x) {
  return (archiveStep5(x) + archiveStep4(x + 6) * 2) % 1009;
}
function archiveStep7(x) {
  return (archiveStep6(x) + archiveStep5(x + 7) * 3) % 1009;
}
function archiveStep8(x) {
  return (archiveStep7(x) + archiveStep6(x + 8) * 4) % 1009;
}
function archiveStep9(x) {
  return (archiveStep8(x) + archiveStep7(x + 9) * 5) % 1009;
}
function archiveStep10(x) {
  return (archiveStep9(x) + archiveStep8(x + 10) * 1) % 1009;
}
function archiveStep11(x) {
  return (archiveStep10(x) + archiveStep9(x + 11) * 2) % 1009;
}
function archiveStep12(x) {
  return (archiveStep11(x) + archiveStep10(x + 12) * 3) % 1009;
}
function archiveStep13(x) {
  return (archiveStep12(x) + archiveStep11(x + 13) * 4) % 1009;
}
function archiveStep14(x) {
  return (archiveStep13(x) + archiveStep12(x + 14) * 5) % 1009;
}
function archiveStep15(x) {
  return (archiveStep14(x) + archiveStep13(x + 15) * 1) % 1009;
}
function archiveStep16(x) {
  return (archiveStep15(x) + archiveStep14(x + 16) * 2) % 1009;
}
function archiveStep17(x) {
  return (archiveStep16(x) + archiveStep15(x + 17) * 3) % 1009;
}
function archiveStep18(x) {
  return (archiveStep17(x) + archiveStep16(x + 18) * 4) % 1009;
}
function archiveStep19(x) {
  return (archiveStep18(x) + archiveStep17(x + 19) * 5) % 1009;
}
function archiveStep20(x) {
  return (archiveStep19(x) + archiveStep18(x + 20) * 1) % 1009;
}
function archiveStep21(x) {
  return (archiveStep20(x) + archiveStep19(x + 21) * 2) % 1009;
}
function archiveStep22(x) {
  return (archiveStep21(x) + archiveStep20(x + 22) * 3) % 1009;
}
function archiveStep23(x) {
  return (archiveStep22(x) + archiveStep21(x + 23) * 4) % 1009;
}
function archiveStep24(x) {
  return (archiveStep23(x) + archiveStep22(x + 24) * 5) % 1009;
}
function archiveStep25(x) {
  return (archiveStep24(x) + archiveStep23(x + 25) * 1) % 1009;
}
function archiveStep26(x) {
  return (archiveStep25(x) + archiveStep24(x + 26) * 2) % 1009;
}
function archiveStep27(x) {
  return (archiveStep26(x) + archiveStep25(x + 27) * 3) % 1009;
}
function archiveStep28(x) {
  return (archiveStep27(x) + archiveStep26(x + 28) * 4) % 1009;
}
function archiveStep29(x) {
  return (archiveStep28(x) + archiveStep27(x + 29) * 5) % 1009;
}
function archiveStep30(x) {
  return (archiveStep29(x) + archiveStep28(x + 30) * 1) % 1009;
}
function archiveStep31(x) {
  return (archiveStep30(x) + archiveStep29(x + 31) * 2) % 1009;
}
function archiveStep32(x) {
  return (archiveStep31(x) + archiveStep30(x + 32) * 3) % 1009;
}
function archiveStep33(x) {
  return (archiveStep32(x) + archiveStep31(x + 33) * 4) % 1009;
}
function archiveStep34(x) {
  return (archiveStep33(x) + archiveStep32(x + 34) * 5) % 1009;
}
function archiveStep35(x) {
  return (archiveStep34(x) + archiveStep33(x + 35) * 1) % 1009;
}
function archiveStep36(x) {
  return (archiveStep35(x) + archiveStep34(x + 36) * 2) % 1009;
}
function archiveStep37(x) {
  return (archiveStep36(x) + archiveStep35(x + 37) * 3) % 1009;
}
function archiveStep38(x) {
  return (archiveStep37(x) + archiveStep36(x + 38) * 4) % 1009;
}
function archiveStep39(x) {
  return (archiveStep38(x) + archiveStep37(x + 39) * 5) % 1009;
}
function archiveReport(n) {
  return "ARCHIVE#" + String(archiveStep39(n)).padStart(4, "0");
}
var ARCHIVE_TABLE;
var init_archive = __esm(() => {
  ARCHIVE_TABLE = [];
  for (let i = 0;i < 8; i++) {
    ARCHIVE_TABLE.push((i * 7 + 3) % 17);
  }
});

// src/codec.js
var exports_codec = {};
__export(exports_codec, {
  codecStep9: () => codecStep9,
  codecStep8: () => codecStep8,
  codecStep7: () => codecStep7,
  codecStep6: () => codecStep6,
  codecStep5: () => codecStep5,
  codecStep4: () => codecStep4,
  codecStep39: () => codecStep39,
  codecStep38: () => codecStep38,
  codecStep37: () => codecStep37,
  codecStep36: () => codecStep36,
  codecStep35: () => codecStep35,
  codecStep34: () => codecStep34,
  codecStep33: () => codecStep33,
  codecStep32: () => codecStep32,
  codecStep31: () => codecStep31,
  codecStep30: () => codecStep30,
  codecStep3: () => codecStep3,
  codecStep29: () => codecStep29,
  codecStep28: () => codecStep28,
  codecStep27: () => codecStep27,
  codecStep26: () => codecStep26,
  codecStep25: () => codecStep25,
  codecStep24: () => codecStep24,
  codecStep23: () => codecStep23,
  codecStep22: () => codecStep22,
  codecStep21: () => codecStep21,
  codecStep20: () => codecStep20,
  codecStep2: () => codecStep2,
  codecStep19: () => codecStep19,
  codecStep18: () => codecStep18,
  codecStep17: () => codecStep17,
  codecStep16: () => codecStep16,
  codecStep15: () => codecStep15,
  codecStep14: () => codecStep14,
  codecStep13: () => codecStep13,
  codecStep12: () => codecStep12,
  codecStep11: () => codecStep11,
  codecStep10: () => codecStep10,
  codecStep1: () => codecStep1,
  codecStep0: () => codecStep0,
  codecReport: () => codecReport
});
function codecStep0(x) {
  return (x * 11 + CODEC_TABLE[x % 8]) % 101;
}
function codecStep1(x) {
  return (codecStep0(x) + codecStep0(x + 1) * 2) % 1009;
}
function codecStep2(x) {
  return (codecStep1(x) + codecStep0(x + 2) * 3) % 1009;
}
function codecStep3(x) {
  return (codecStep2(x) + codecStep1(x + 3) * 4) % 1009;
}
function codecStep4(x) {
  return (codecStep3(x) + codecStep2(x + 4) * 5) % 1009;
}
function codecStep5(x) {
  return (codecStep4(x) + codecStep3(x + 5) * 1) % 1009;
}
function codecStep6(x) {
  return (codecStep5(x) + codecStep4(x + 6) * 2) % 1009;
}
function codecStep7(x) {
  return (codecStep6(x) + codecStep5(x + 7) * 3) % 1009;
}
function codecStep8(x) {
  return (codecStep7(x) + codecStep6(x + 8) * 4) % 1009;
}
function codecStep9(x) {
  return (codecStep8(x) + codecStep7(x + 9) * 5) % 1009;
}
function codecStep10(x) {
  return (codecStep9(x) + codecStep8(x + 10) * 1) % 1009;
}
function codecStep11(x) {
  return (codecStep10(x) + codecStep9(x + 11) * 2) % 1009;
}
function codecStep12(x) {
  return (codecStep11(x) + codecStep10(x + 12) * 3) % 1009;
}
function codecStep13(x) {
  return (codecStep12(x) + codecStep11(x + 13) * 4) % 1009;
}
function codecStep14(x) {
  return (codecStep13(x) + codecStep12(x + 14) * 5) % 1009;
}
function codecStep15(x) {
  return (codecStep14(x) + codecStep13(x + 15) * 1) % 1009;
}
function codecStep16(x) {
  return (codecStep15(x) + codecStep14(x + 16) * 2) % 1009;
}
function codecStep17(x) {
  return (codecStep16(x) + codecStep15(x + 17) * 3) % 1009;
}
function codecStep18(x) {
  return (codecStep17(x) + codecStep16(x + 18) * 4) % 1009;
}
function codecStep19(x) {
  return (codecStep18(x) + codecStep17(x + 19) * 5) % 1009;
}
function codecStep20(x) {
  return (codecStep19(x) + codecStep18(x + 20) * 1) % 1009;
}
function codecStep21(x) {
  return (codecStep20(x) + codecStep19(x + 21) * 2) % 1009;
}
function codecStep22(x) {
  return (codecStep21(x) + codecStep20(x + 22) * 3) % 1009;
}
function codecStep23(x) {
  return (codecStep22(x) + codecStep21(x + 23) * 4) % 1009;
}
function codecStep24(x) {
  return (codecStep23(x) + codecStep22(x + 24) * 5) % 1009;
}
function codecStep25(x) {
  return (codecStep24(x) + codecStep23(x + 25) * 1) % 1009;
}
function codecStep26(x) {
  return (codecStep25(x) + codecStep24(x + 26) * 2) % 1009;
}
function codecStep27(x) {
  return (codecStep26(x) + codecStep25(x + 27) * 3) % 1009;
}
function codecStep28(x) {
  return (codecStep27(x) + codecStep26(x + 28) * 4) % 1009;
}
function codecStep29(x) {
  return (codecStep28(x) + codecStep27(x + 29) * 5) % 1009;
}
function codecStep30(x) {
  return (codecStep29(x) + codecStep28(x + 30) * 1) % 1009;
}
function codecStep31(x) {
  return (codecStep30(x) + codecStep29(x + 31) * 2) % 1009;
}
function codecStep32(x) {
  return (codecStep31(x) + codecStep30(x + 32) * 3) % 1009;
}
function codecStep33(x) {
  return (codecStep32(x) + codecStep31(x + 33) * 4) % 1009;
}
function codecStep34(x) {
  return (codecStep33(x) + codecStep32(x + 34) * 5) % 1009;
}
function codecStep35(x) {
  return (codecStep34(x) + codecStep33(x + 35) * 1) % 1009;
}
function codecStep36(x) {
  return (codecStep35(x) + codecStep34(x + 36) * 2) % 1009;
}
function codecStep37(x) {
  return (codecStep36(x) + codecStep35(x + 37) * 3) % 1009;
}
function codecStep38(x) {
  return (codecStep37(x) + codecStep36(x + 38) * 4) % 1009;
}
function codecStep39(x) {
  return (codecStep38(x) + codecStep37(x + 39) * 5) % 1009;
}
function codecReport(n) {
  return "CODEC#" + codecStep39(n);
}
var CODEC_TABLE;
var init_codec = __esm(() => {
  CODEC_TABLE = [];
  for (let i = 0;i < 8; i++) {
    CODEC_TABLE.push((i * 11 + 3) % 17);
  }
});

// src/ledger.js
var exports_ledger = {};
__export(exports_ledger, {
  ledgerStep9: () => ledgerStep9,
  ledgerStep8: () => ledgerStep8,
  ledgerStep7: () => ledgerStep7,
  ledgerStep6: () => ledgerStep6,
  ledgerStep5: () => ledgerStep5,
  ledgerStep4: () => ledgerStep4,
  ledgerStep39: () => ledgerStep39,
  ledgerStep38: () => ledgerStep38,
  ledgerStep37: () => ledgerStep37,
  ledgerStep36: () => ledgerStep36,
  ledgerStep35: () => ledgerStep35,
  ledgerStep34: () => ledgerStep34,
  ledgerStep33: () => ledgerStep33,
  ledgerStep32: () => ledgerStep32,
  ledgerStep31: () => ledgerStep31,
  ledgerStep30: () => ledgerStep30,
  ledgerStep3: () => ledgerStep3,
  ledgerStep29: () => ledgerStep29,
  ledgerStep28: () => ledgerStep28,
  ledgerStep27: () => ledgerStep27,
  ledgerStep26: () => ledgerStep26,
  ledgerStep25: () => ledgerStep25,
  ledgerStep24: () => ledgerStep24,
  ledgerStep23: () => ledgerStep23,
  ledgerStep22: () => ledgerStep22,
  ledgerStep21: () => ledgerStep21,
  ledgerStep20: () => ledgerStep20,
  ledgerStep2: () => ledgerStep2,
  ledgerStep19: () => ledgerStep19,
  ledgerStep18: () => ledgerStep18,
  ledgerStep17: () => ledgerStep17,
  ledgerStep16: () => ledgerStep16,
  ledgerStep15: () => ledgerStep15,
  ledgerStep14: () => ledgerStep14,
  ledgerStep13: () => ledgerStep13,
  ledgerStep12: () => ledgerStep12,
  ledgerStep11: () => ledgerStep11,
  ledgerStep10: () => ledgerStep10,
  ledgerStep1: () => ledgerStep1,
  ledgerStep0: () => ledgerStep0,
  ledgerReport: () => ledgerReport
});
function ledgerStep0(x) {
  return (x * 13 + LEDGER_TABLE[x % 8]) % 101;
}
function ledgerStep1(x) {
  return (ledgerStep0(x) + ledgerStep0(x + 1) * 2) % 1009;
}
function ledgerStep2(x) {
  return (ledgerStep1(x) + ledgerStep0(x + 2) * 3) % 1009;
}
function ledgerStep3(x) {
  return (ledgerStep2(x) + ledgerStep1(x + 3) * 4) % 1009;
}
function ledgerStep4(x) {
  return (ledgerStep3(x) + ledgerStep2(x + 4) * 5) % 1009;
}
function ledgerStep5(x) {
  return (ledgerStep4(x) + ledgerStep3(x + 5) * 1) % 1009;
}
function ledgerStep6(x) {
  return (ledgerStep5(x) + ledgerStep4(x + 6) * 2) % 1009;
}
function ledgerStep7(x) {
  return (ledgerStep6(x) + ledgerStep5(x + 7) * 3) % 1009;
}
function ledgerStep8(x) {
  return (ledgerStep7(x) + ledgerStep6(x + 8) * 4) % 1009;
}
function ledgerStep9(x) {
  return (ledgerStep8(x) + ledgerStep7(x + 9) * 5) % 1009;
}
function ledgerStep10(x) {
  return (ledgerStep9(x) + ledgerStep8(x + 10) * 1) % 1009;
}
function ledgerStep11(x) {
  return (ledgerStep10(x) + ledgerStep9(x + 11) * 2) % 1009;
}
function ledgerStep12(x) {
  return (ledgerStep11(x) + ledgerStep10(x + 12) * 3) % 1009;
}
function ledgerStep13(x) {
  return (ledgerStep12(x) + ledgerStep11(x + 13) * 4) % 1009;
}
function ledgerStep14(x) {
  return (ledgerStep13(x) + ledgerStep12(x + 14) * 5) % 1009;
}
function ledgerStep15(x) {
  return (ledgerStep14(x) + ledgerStep13(x + 15) * 1) % 1009;
}
function ledgerStep16(x) {
  return (ledgerStep15(x) + ledgerStep14(x + 16) * 2) % 1009;
}
function ledgerStep17(x) {
  return (ledgerStep16(x) + ledgerStep15(x + 17) * 3) % 1009;
}
function ledgerStep18(x) {
  return (ledgerStep17(x) + ledgerStep16(x + 18) * 4) % 1009;
}
function ledgerStep19(x) {
  return (ledgerStep18(x) + ledgerStep17(x + 19) * 5) % 1009;
}
function ledgerStep20(x) {
  return (ledgerStep19(x) + ledgerStep18(x + 20) * 1) % 1009;
}
function ledgerStep21(x) {
  return (ledgerStep20(x) + ledgerStep19(x + 21) * 2) % 1009;
}
function ledgerStep22(x) {
  return (ledgerStep21(x) + ledgerStep20(x + 22) * 3) % 1009;
}
function ledgerStep23(x) {
  return (ledgerStep22(x) + ledgerStep21(x + 23) * 4) % 1009;
}
function ledgerStep24(x) {
  return (ledgerStep23(x) + ledgerStep22(x + 24) * 5) % 1009;
}
function ledgerStep25(x) {
  return (ledgerStep24(x) + ledgerStep23(x + 25) * 1) % 1009;
}
function ledgerStep26(x) {
  return (ledgerStep25(x) + ledgerStep24(x + 26) * 2) % 1009;
}
function ledgerStep27(x) {
  return (ledgerStep26(x) + ledgerStep25(x + 27) * 3) % 1009;
}
function ledgerStep28(x) {
  return (ledgerStep27(x) + ledgerStep26(x + 28) * 4) % 1009;
}
function ledgerStep29(x) {
  return (ledgerStep28(x) + ledgerStep27(x + 29) * 5) % 1009;
}
function ledgerStep30(x) {
  return (ledgerStep29(x) + ledgerStep28(x + 30) * 1) % 1009;
}
function ledgerStep31(x) {
  return (ledgerStep30(x) + ledgerStep29(x + 31) * 2) % 1009;
}
function ledgerStep32(x) {
  return (ledgerStep31(x) + ledgerStep30(x + 32) * 3) % 1009;
}
function ledgerStep33(x) {
  return (ledgerStep32(x) + ledgerStep31(x + 33) * 4) % 1009;
}
function ledgerStep34(x) {
  return (ledgerStep33(x) + ledgerStep32(x + 34) * 5) % 1009;
}
function ledgerStep35(x) {
  return (ledgerStep34(x) + ledgerStep33(x + 35) * 1) % 1009;
}
function ledgerStep36(x) {
  return (ledgerStep35(x) + ledgerStep34(x + 36) * 2) % 1009;
}
function ledgerStep37(x) {
  return (ledgerStep36(x) + ledgerStep35(x + 37) * 3) % 1009;
}
function ledgerStep38(x) {
  return (ledgerStep37(x) + ledgerStep36(x + 38) * 4) % 1009;
}
function ledgerStep39(x) {
  return (ledgerStep38(x) + ledgerStep37(x + 39) * 5) % 1009;
}
function ledgerReport(n) {
  return "LEDGER#" + ledgerStep39(n);
}
var LEDGER_TABLE;
var init_ledger = __esm(() => {
  LEDGER_TABLE = [];
  for (let i = 0;i < 8; i++) {
    LEDGER_TABLE.push((i * 13 + 3) % 17);
  }
});

// src/router.js
var exports_router = {};
__export(exports_router, {
  routerStep9: () => routerStep9,
  routerStep8: () => routerStep8,
  routerStep7: () => routerStep7,
  routerStep6: () => routerStep6,
  routerStep5: () => routerStep5,
  routerStep4: () => routerStep4,
  routerStep39: () => routerStep39,
  routerStep38: () => routerStep38,
  routerStep37: () => routerStep37,
  routerStep36: () => routerStep36,
  routerStep35: () => routerStep35,
  routerStep34: () => routerStep34,
  routerStep33: () => routerStep33,
  routerStep32: () => routerStep32,
  routerStep31: () => routerStep31,
  routerStep30: () => routerStep30,
  routerStep3: () => routerStep3,
  routerStep29: () => routerStep29,
  routerStep28: () => routerStep28,
  routerStep27: () => routerStep27,
  routerStep26: () => routerStep26,
  routerStep25: () => routerStep25,
  routerStep24: () => routerStep24,
  routerStep23: () => routerStep23,
  routerStep22: () => routerStep22,
  routerStep21: () => routerStep21,
  routerStep20: () => routerStep20,
  routerStep2: () => routerStep2,
  routerStep19: () => routerStep19,
  routerStep18: () => routerStep18,
  routerStep17: () => routerStep17,
  routerStep16: () => routerStep16,
  routerStep15: () => routerStep15,
  routerStep14: () => routerStep14,
  routerStep13: () => routerStep13,
  routerStep12: () => routerStep12,
  routerStep11: () => routerStep11,
  routerStep10: () => routerStep10,
  routerStep1: () => routerStep1,
  routerStep0: () => routerStep0,
  routerReport: () => routerReport
});
function routerStep0(x) {
  return (x * 17 + ROUTER_TABLE[x % 8]) % 101;
}
function routerStep1(x) {
  return (routerStep0(x) + routerStep0(x + 1) * 2) % 1009;
}
function routerStep2(x) {
  return (routerStep1(x) + routerStep0(x + 2) * 3) % 1009;
}
function routerStep3(x) {
  return (routerStep2(x) + routerStep1(x + 3) * 4) % 1009;
}
function routerStep4(x) {
  return (routerStep3(x) + routerStep2(x + 4) * 5) % 1009;
}
function routerStep5(x) {
  return (routerStep4(x) + routerStep3(x + 5) * 1) % 1009;
}
function routerStep6(x) {
  return (routerStep5(x) + routerStep4(x + 6) * 2) % 1009;
}
function routerStep7(x) {
  return (routerStep6(x) + routerStep5(x + 7) * 3) % 1009;
}
function routerStep8(x) {
  return (routerStep7(x) + routerStep6(x + 8) * 4) % 1009;
}
function routerStep9(x) {
  return (routerStep8(x) + routerStep7(x + 9) * 5) % 1009;
}
function routerStep10(x) {
  return (routerStep9(x) + routerStep8(x + 10) * 1) % 1009;
}
function routerStep11(x) {
  return (routerStep10(x) + routerStep9(x + 11) * 2) % 1009;
}
function routerStep12(x) {
  return (routerStep11(x) + routerStep10(x + 12) * 3) % 1009;
}
function routerStep13(x) {
  return (routerStep12(x) + routerStep11(x + 13) * 4) % 1009;
}
function routerStep14(x) {
  return (routerStep13(x) + routerStep12(x + 14) * 5) % 1009;
}
function routerStep15(x) {
  return (routerStep14(x) + routerStep13(x + 15) * 1) % 1009;
}
function routerStep16(x) {
  return (routerStep15(x) + routerStep14(x + 16) * 2) % 1009;
}
function routerStep17(x) {
  return (routerStep16(x) + routerStep15(x + 17) * 3) % 1009;
}
function routerStep18(x) {
  return (routerStep17(x) + routerStep16(x + 18) * 4) % 1009;
}
function routerStep19(x) {
  return (routerStep18(x) + routerStep17(x + 19) * 5) % 1009;
}
function routerStep20(x) {
  return (routerStep19(x) + routerStep18(x + 20) * 1) % 1009;
}
function routerStep21(x) {
  return (routerStep20(x) + routerStep19(x + 21) * 2) % 1009;
}
function routerStep22(x) {
  return (routerStep21(x) + routerStep20(x + 22) * 3) % 1009;
}
function routerStep23(x) {
  return (routerStep22(x) + routerStep21(x + 23) * 4) % 1009;
}
function routerStep24(x) {
  return (routerStep23(x) + routerStep22(x + 24) * 5) % 1009;
}
function routerStep25(x) {
  return (routerStep24(x) + routerStep23(x + 25) * 1) % 1009;
}
function routerStep26(x) {
  return (routerStep25(x) + routerStep24(x + 26) * 2) % 1009;
}
function routerStep27(x) {
  return (routerStep26(x) + routerStep25(x + 27) * 3) % 1009;
}
function routerStep28(x) {
  return (routerStep27(x) + routerStep26(x + 28) * 4) % 1009;
}
function routerStep29(x) {
  return (routerStep28(x) + routerStep27(x + 29) * 5) % 1009;
}
function routerStep30(x) {
  return (routerStep29(x) + routerStep28(x + 30) * 1) % 1009;
}
function routerStep31(x) {
  return (routerStep30(x) + routerStep29(x + 31) * 2) % 1009;
}
function routerStep32(x) {
  return (routerStep31(x) + routerStep30(x + 32) * 3) % 1009;
}
function routerStep33(x) {
  return (routerStep32(x) + routerStep31(x + 33) * 4) % 1009;
}
function routerStep34(x) {
  return (routerStep33(x) + routerStep32(x + 34) * 5) % 1009;
}
function routerStep35(x) {
  return (routerStep34(x) + routerStep33(x + 35) * 1) % 1009;
}
function routerStep36(x) {
  return (routerStep35(x) + routerStep34(x + 36) * 2) % 1009;
}
function routerStep37(x) {
  return (routerStep36(x) + routerStep35(x + 37) * 3) % 1009;
}
function routerStep38(x) {
  return (routerStep37(x) + routerStep36(x + 38) * 4) % 1009;
}
function routerStep39(x) {
  return (routerStep38(x) + routerStep37(x + 39) * 5) % 1009;
}
function routerReport(n) {
  return "ROUTER#" + routerStep39(n);
}
var ROUTER_TABLE;
var init_router = __esm(() => {
  ROUTER_TABLE = [];
  for (let i = 0;i < 8; i++) {
    ROUTER_TABLE.push((i * 17 + 3) % 17);
  }
});

// src/duration.js
var exports_duration = {};
__export(exports_duration, {
  fmtShort: () => fmtShort,
  fmtLong: () => fmtLong,
  DURATION_WEEK_UNIT: () => DURATION_WEEK_UNIT,
  DURATION_REGION_MARK: () => DURATION_REGION_MARK
});
function fmtShort(ms) {
  var msAbs = Math.abs(ms);
  if (msAbs >= d) {
    return Math.round(ms / d) + "d";
  }
  if (msAbs >= h) {
    return Math.round(ms / h) + "h";
  }
  if (msAbs >= m) {
    return Math.round(ms / m) + "m";
  }
  if (msAbs >= s) {
    return Math.round(ms / s) + "s";
  }
  return ms + "ms";
}
function fmtLong(ms) {
  var msAbs = Math.abs(ms);
  if (msAbs >= d) {
    return plural(ms, msAbs, d, "day");
  }
  if (msAbs >= h) {
    return plural(ms, msAbs, h, "hour");
  }
  if (msAbs >= m) {
    return plural(ms, msAbs, m, "minute");
  }
  if (msAbs >= s) {
    return plural(ms, msAbs, s, "second");
  }
  return ms + " ms";
}
function plural(ms, msAbs, n, name) {
  var isPlural = msAbs >= n * 1.5;
  return Math.round(ms / n) + " " + name + (isPlural ? "s" : "");
}
var s = 1000, m, h, d, DURATION_REGION_MARK = "DURATION-REGION-MARK", DURATION_WEEK_UNIT = "w";
var init_duration = __esm(() => {
  m = s * 60;
  h = m * 60;
  d = h * 24;
});

// src/elapsed.js
var exports_elapsed = {};
__export(exports_elapsed, {
  fmtShort: () => fmtShort2,
  fmtLong: () => fmtLong2,
  ELAPSED_REGION_MARK: () => ELAPSED_REGION_MARK
});
function fmtShort2(ms) {
  var msAbs = Math.abs(ms);
  if (msAbs >= d2) {
    return Math.round(ms / d2) + "d";
  }
  if (msAbs >= h2) {
    return Math.round(ms / h2) + "h";
  }
  if (msAbs >= m2) {
    return Math.round(ms / m2) + "m";
  }
  if (msAbs >= s2) {
    return Math.round(ms / s2) + "s";
  }
  return ms + "ms";
}
function fmtLong2(ms) {
  var msAbs = Math.abs(ms);
  if (msAbs >= d2) {
    return plural2(ms, msAbs, d2, "day");
  }
  if (msAbs >= h2) {
    return plural2(ms, msAbs, h2, "hour");
  }
  if (msAbs >= m2) {
    return plural2(ms, msAbs, m2, "minute");
  }
  if (msAbs >= s2) {
    return plural2(ms, msAbs, s2, "second");
  }
  return ms + " ms";
}
function plural2(ms, msAbs, n, name) {
  var isPlural = msAbs >= n * 1.5;
  return Math.round(ms / n) + " " + name + (isPlural ? "s" : "");
}
var s2 = 1000, m2, h2, d2, ELAPSED_REGION_MARK = "ELAPSED-REGION-MARK";
var init_elapsed = __esm(() => {
  m2 = s2 * 60;
  h2 = m2 * 60;
  d2 = h2 * 24;
});

// src/loader.cjs
var require_loader = __commonJS((exports2, module2) => {
  function unitsReport2(n) {
    const { unitsReport: report } = (init_units(), __toCommonJS(exports_units));
    return report(n);
  }
  function paletteReport2(n) {
    const { paletteReport: report } = (init_palette(), __toCommonJS(exports_palette));
    return report(n);
  }
  function archiveReport2(n) {
    const { archiveReport: report } = (init_archive(), __toCommonJS(exports_archive));
    return report(n);
  }
  function codecReport2(n) {
    const { codecReport: report } = (init_codec(), __toCommonJS(exports_codec));
    return report(n);
  }
  function ledgerReport2(n) {
    const { ledgerReport: report } = (init_ledger(), __toCommonJS(exports_ledger));
    return report(n);
  }
  function routerReport2(n) {
    const { routerReport: report } = (init_router(), __toCommonJS(exports_router));
    return report(n);
  }
  function durationReport(n) {
    const lib = (init_duration(), __toCommonJS(exports_duration));
    return lib.DURATION_REGION_MARK.length + " " + lib.fmtShort(n * 1000) + " " + lib.fmtLong(n * 60000) + " " + lib.DURATION_WEEK_UNIT;
  }
  function elapsedReport(n) {
    const lib = (init_elapsed(), __toCommonJS(exports_elapsed));
    return lib.ELAPSED_REGION_MARK.length + " ELAPSED#" + lib.fmtShort(n * 1000) + " " + lib.fmtLong(n * 60000);
  }
  module2.exports = { unitsReport: unitsReport2, paletteReport: paletteReport2, archiveReport: archiveReport2, codecReport: codecReport2, ledgerReport: ledgerReport2, routerReport: routerReport2, durationReport, elapsedReport };
});

// node_modules/ms/index.js
var require_ms = __commonJS((exports2, module2) => {
  var s3 = 1000;
  var m3 = s3 * 60;
  var h3 = m3 * 60;
  var d3 = h3 * 24;
  var w = d3 * 7;
  var y = d3 * 365.25;
  module2.exports = function(val, options) {
    options = options || {};
    var type = typeof val;
    if (type === "string" && val.length > 0) {
      return parse(val);
    } else if (type === "number" && isFinite(val)) {
      return options.long ? fmtLong3(val) : fmtShort3(val);
    }
    throw new Error("val is not a non-empty string or a valid number. val=" + JSON.stringify(val));
  };
  function parse(str) {
    str = String(str);
    if (str.length > 100) {
      return;
    }
    var match = /^(-?(?:\d+)?\.?\d+) *(milliseconds?|msecs?|ms|seconds?|secs?|s|minutes?|mins?|m|hours?|hrs?|h|days?|d|weeks?|w|years?|yrs?|y)?$/i.exec(str);
    if (!match) {
      return;
    }
    var n = parseFloat(match[1]);
    var type = (match[2] || "ms").toLowerCase();
    switch (type) {
      case "years":
      case "year":
      case "yrs":
      case "yr":
      case "y":
        return n * y;
      case "weeks":
      case "week":
      case "w":
        return n * w;
      case "days":
      case "day":
      case "d":
        return n * d3;
      case "hours":
      case "hour":
      case "hrs":
      case "hr":
      case "h":
        return n * h3;
      case "minutes":
      case "minute":
      case "mins":
      case "min":
      case "m":
        return n * m3;
      case "seconds":
      case "second":
      case "secs":
      case "sec":
      case "s":
        return n * s3;
      case "milliseconds":
      case "millisecond":
      case "msecs":
      case "msec":
      case "ms":
        return n;
      default:
        return;
    }
  }
  function fmtShort3(ms) {
    var msAbs = Math.abs(ms);
    if (msAbs >= d3) {
      return Math.round(ms / d3) + "d";
    }
    if (msAbs >= h3) {
      return Math.round(ms / h3) + "h";
    }
    if (msAbs >= m3) {
      return Math.round(ms / m3) + "m";
    }
    if (msAbs >= s3) {
      return Math.round(ms / s3) + "s";
    }
    return ms + "ms";
  }
  function fmtLong3(ms) {
    var msAbs = Math.abs(ms);
    if (msAbs >= d3) {
      return plural3(ms, msAbs, d3, "day");
    }
    if (msAbs >= h3) {
      return plural3(ms, msAbs, h3, "hour");
    }
    if (msAbs >= m3) {
      return plural3(ms, msAbs, m3, "minute");
    }
    if (msAbs >= s3) {
      return plural3(ms, msAbs, s3, "second");
    }
    return ms + " ms";
  }
  function plural3(ms, msAbs, n, name) {
    var isPlural = msAbs >= n * 1.5;
    return Math.round(ms / n) + " " + name + (isPlural ? "s" : "");
  }
});

// src/vendor/clock.cjs
var require_clock = __commonJS((exports2, module2) => {
  var origin = 1000;
  function tick(n) {
    return origin + n * 60;
  }
  function tock(n) {
    return origin - n;
  }
  module2.exports = { tick, tock };
});

// src/report.cjs
var require_report = __commonJS((exports2, module2) => {
  var ms = require_ms();
  var clock = require_clock();
  function report(loader) {
    const lines = [
      `units: ${loader.unitsReport(5)}`,
      `palette: ${loader.paletteReport(7)}`,
      `archive: ${loader.archiveReport(7)}`,
      `codec: ${loader.codecReport(5)}`,
      `ledger: ${loader.ledgerReport(6)}`,
      `router: ${loader.routerReport(6)}`,
      `duration: ${loader.durationReport(90)}`,
      `elapsed: ${loader.elapsedReport(45)}`,
      `ms: ${ms(90000)} ${ms("2h")}`,
      `clock: ${clock.tick(3)}`
    ];
    for (const line of lines) {
      console.log(line);
    }
  }
  module2.exports = { report };
});

// src/main.js
var import_loader = __toESM(require_loader(), 1);
var import_report = __toESM(require_report(), 1);
import_report.report(import_loader.default);
})
