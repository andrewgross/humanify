// @bun @bun-cjs
(function(exports, require, module, __filename, __dirname) {var __defProp = Object.defineProperty;
var __getOwnPropNames = Object.getOwnPropertyNames;
var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
var __hasOwnProp = Object.prototype.hasOwnProperty;
function __accessProp(key) {
  return this[key];
}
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

// src/mark.js
function mark(label, value) {
  return label + " " + value;
}

// src/trays.js
var exports_trays = {};
__export(exports_trays, {
  traysReport: () => traysReport,
  fillTrays: () => fillTrays,
  TRAYS_STEP_9: () => TRAYS_STEP_9,
  TRAYS_STEP_8: () => TRAYS_STEP_8,
  TRAYS_STEP_7: () => TRAYS_STEP_7,
  TRAYS_STEP_6: () => TRAYS_STEP_6,
  TRAYS_STEP_5: () => TRAYS_STEP_5,
  TRAYS_STEP_4: () => TRAYS_STEP_4,
  TRAYS_STEP_3: () => TRAYS_STEP_3,
  TRAYS_STEP_2: () => TRAYS_STEP_2,
  TRAYS_STEP_17: () => TRAYS_STEP_17,
  TRAYS_STEP_16: () => TRAYS_STEP_16,
  TRAYS_STEP_15: () => TRAYS_STEP_15,
  TRAYS_STEP_14: () => TRAYS_STEP_14,
  TRAYS_STEP_13: () => TRAYS_STEP_13,
  TRAYS_STEP_12: () => TRAYS_STEP_12,
  TRAYS_STEP_11: () => TRAYS_STEP_11,
  TRAYS_STEP_10: () => TRAYS_STEP_10,
  TRAYS_STEP_1: () => TRAYS_STEP_1,
  TRAYS_STEP_0: () => TRAYS_STEP_0
});
function fillTrays(seed) {
  trayOne = mark("TRAY-ONE#", seed + 11);
  trayTwo = mark("TRAY-TWO#", seed + 12);
  trayThree = mark("TRAY-THREE#", seed + 13);
  trayFour = mark("TRAY-FOUR#", seed + 14);
}
function traysReport(seed) {
  fillTrays(seed);
  return [trayOne, trayTwo, trayThree, trayFour].join(" ");
}
var trayOne = null, trayTwo = null, trayThree = null, trayFour = null, TRAYS_STEP_0 = (n) => n * 11 % 97 + 0, TRAYS_STEP_1 = (n) => n * 18 % 98 + 1, TRAYS_STEP_2 = (n) => n * 25 % 99 + 2, TRAYS_STEP_3 = (n) => n * 32 % 100 + 3, TRAYS_STEP_4 = (n) => n * 39 % 101 + 4, TRAYS_STEP_5 = (n) => n * 46 % 102 + 5, TRAYS_STEP_6 = (n) => n * 53 % 103 + 6, TRAYS_STEP_7 = (n) => n * 60 % 104 + 7, TRAYS_STEP_8 = (n) => n * 67 % 105 + 8, TRAYS_STEP_9 = (n) => n * 74 % 106 + 9, TRAYS_STEP_10 = (n) => n * 81 % 107 + 10, TRAYS_STEP_11 = (n) => n * 88 % 108 + 11, TRAYS_STEP_12 = (n) => n * 95 % 109 + 12, TRAYS_STEP_13 = (n) => n * 102 % 110 + 13, TRAYS_STEP_14 = (n) => n * 109 % 111 + 14, TRAYS_STEP_15 = (n) => n * 116 % 112 + 15, TRAYS_STEP_16 = (n) => n * 123 % 113 + 16, TRAYS_STEP_17 = (n) => n * 130 % 114 + 17;
var init_trays = () => {};

// src/racks.js
var exports_racks = {};
__export(exports_racks, {
  racksReport: () => racksReport,
  fillRacks: () => fillRacks,
  RACKS_STEP_9: () => RACKS_STEP_9,
  RACKS_STEP_8: () => RACKS_STEP_8,
  RACKS_STEP_7: () => RACKS_STEP_7,
  RACKS_STEP_6: () => RACKS_STEP_6,
  RACKS_STEP_5: () => RACKS_STEP_5,
  RACKS_STEP_4: () => RACKS_STEP_4,
  RACKS_STEP_3: () => RACKS_STEP_3,
  RACKS_STEP_2: () => RACKS_STEP_2,
  RACKS_STEP_17: () => RACKS_STEP_17,
  RACKS_STEP_16: () => RACKS_STEP_16,
  RACKS_STEP_15: () => RACKS_STEP_15,
  RACKS_STEP_14: () => RACKS_STEP_14,
  RACKS_STEP_13: () => RACKS_STEP_13,
  RACKS_STEP_12: () => RACKS_STEP_12,
  RACKS_STEP_11: () => RACKS_STEP_11,
  RACKS_STEP_10: () => RACKS_STEP_10,
  RACKS_STEP_1: () => RACKS_STEP_1,
  RACKS_STEP_0: () => RACKS_STEP_0
});
function fillRacks(seed) {
  rackOne = mark("RACK-ONE#", seed * 23);
  rackTwo = mark("RACK-TWO#", seed * 24);
  rackThree = mark("RACK-THREE#", seed * 25);
}
function racksReport(seed) {
  fillRacks(seed);
  return [rackOne, rackTwo, rackThree].map(String).join(" ");
}
var rackOne = null, rackTwo = null, rackThree = null, RACKS_STEP_0 = (n) => n * 23 % 97 + 0, RACKS_STEP_1 = (n) => n * 30 % 98 + 1, RACKS_STEP_2 = (n) => n * 37 % 99 + 2, RACKS_STEP_3 = (n) => n * 44 % 100 + 3, RACKS_STEP_4 = (n) => n * 51 % 101 + 4, RACKS_STEP_5 = (n) => n * 58 % 102 + 5, RACKS_STEP_6 = (n) => n * 65 % 103 + 6, RACKS_STEP_7 = (n) => n * 72 % 104 + 7, RACKS_STEP_8 = (n) => n * 79 % 105 + 8, RACKS_STEP_9 = (n) => n * 86 % 106 + 9, RACKS_STEP_10 = (n) => n * 93 % 107 + 10, RACKS_STEP_11 = (n) => n * 100 % 108 + 11, RACKS_STEP_12 = (n) => n * 107 % 109 + 12, RACKS_STEP_13 = (n) => n * 114 % 110 + 13, RACKS_STEP_14 = (n) => n * 121 % 111 + 14, RACKS_STEP_15 = (n) => n * 128 % 112 + 15, RACKS_STEP_16 = (n) => n * 135 % 113 + 16, RACKS_STEP_17 = (n) => n * 142 % 114 + 17;
var init_racks = () => {};

// src/bins.js
var exports_bins = {};
__export(exports_bins, {
  fillBins: () => fillBins,
  binsReport: () => binsReport,
  BINS_STEP_9: () => BINS_STEP_9,
  BINS_STEP_8: () => BINS_STEP_8,
  BINS_STEP_7: () => BINS_STEP_7,
  BINS_STEP_6: () => BINS_STEP_6,
  BINS_STEP_5: () => BINS_STEP_5,
  BINS_STEP_4: () => BINS_STEP_4,
  BINS_STEP_3: () => BINS_STEP_3,
  BINS_STEP_2: () => BINS_STEP_2,
  BINS_STEP_17: () => BINS_STEP_17,
  BINS_STEP_16: () => BINS_STEP_16,
  BINS_STEP_15: () => BINS_STEP_15,
  BINS_STEP_14: () => BINS_STEP_14,
  BINS_STEP_13: () => BINS_STEP_13,
  BINS_STEP_12: () => BINS_STEP_12,
  BINS_STEP_11: () => BINS_STEP_11,
  BINS_STEP_10: () => BINS_STEP_10,
  BINS_STEP_1: () => BINS_STEP_1,
  BINS_STEP_0: () => BINS_STEP_0
});
function fillBins(seed) {
  binOne = mark("BIN-ONE#", seed - 37);
  binTwo = mark("BIN-TWO#", seed - 38);
  binThree = mark("BIN-THREE#", seed - 39);
}
function binsReport(seed) {
  fillBins(seed);
  return [binOne, binTwo, binThree].reverse().join(" ");
}
var binOne = null, binTwo = null, binThree = null, BINS_STEP_0 = (n) => n * 37 % 97 + 0, BINS_STEP_1 = (n) => n * 44 % 98 + 1, BINS_STEP_2 = (n) => n * 51 % 99 + 2, BINS_STEP_3 = (n) => n * 58 % 100 + 3, BINS_STEP_4 = (n) => n * 65 % 101 + 4, BINS_STEP_5 = (n) => n * 72 % 102 + 5, BINS_STEP_6 = (n) => n * 79 % 103 + 6, BINS_STEP_7 = (n) => n * 86 % 104 + 7, BINS_STEP_8 = (n) => n * 93 % 105 + 8, BINS_STEP_9 = (n) => n * 100 % 106 + 9, BINS_STEP_10 = (n) => n * 107 % 107 + 10, BINS_STEP_11 = (n) => n * 114 % 108 + 11, BINS_STEP_12 = (n) => n * 121 % 109 + 12, BINS_STEP_13 = (n) => n * 128 % 110 + 13, BINS_STEP_14 = (n) => n * 135 % 111 + 14, BINS_STEP_15 = (n) => n * 142 % 112 + 15, BINS_STEP_16 = (n) => n * 149 % 113 + 16, BINS_STEP_17 = (n) => n * 156 % 114 + 17;
var init_bins = () => {};

// src/loader.cjs
var require_loader = __commonJS((exports2, module2) => {
  module2.exports = {
    run() {
      const trays = (init_trays(), __toCommonJS(exports_trays));
      const racks = (init_racks(), __toCommonJS(exports_racks));
      const bins = (init_bins(), __toCommonJS(exports_bins));
      return [trays.traysReport(3), racks.racksReport(4), bins.binsReport(5)].join(`
`);
    }
  };
});

// src/main.js
var loader = require_loader();
console.log(loader.run());
})
