(function (root) {
  'use strict';

  function parseCssColor(raw) {
    if (typeof raw !== 'string') return null;
    var s = raw.trim().toLowerCase();
    if (s.startsWith('#')) {
      var hex = s.slice(1);
      if (hex.length === 3) {
        hex = hex[0] + hex[0] + hex[1] + hex[1] + hex[2] + hex[2];
      }
      if (hex.length !== 6) return null;
      var n = parseInt(hex, 16);
      if (Number.isNaN(n)) return null;
      return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255, a: 1 };
    }
    var m = s.match(/^rgba?\(\s*([\d.]+)\s*[,\s]\s*([\d.]+)\s*[,\s]\s*([\d.]+)(?:\s*[,/]\s*([\d.]+))?\s*\)$/);
    if (!m) return null;
    return {
      r: Number(m[1]),
      g: Number(m[2]),
      b: Number(m[3]),
      a: m[4] === undefined ? 1 : Number(m[4]),
    };
  }

  function channelLuminance(c8) {
    var s = c8 / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  }

  function relativeLuminance(rgb) {
    if (!rgb) return NaN;
    return (
      0.2126 * channelLuminance(rgb.r) +
      0.7152 * channelLuminance(rgb.g) +
      0.0722 * channelLuminance(rgb.b)
    );
  }

  function contrastRatio(fgRaw, bgRaw) {
    var fg = typeof fgRaw === 'string' ? parseCssColor(fgRaw) : fgRaw;
    var bg = typeof bgRaw === 'string' ? parseCssColor(bgRaw) : bgRaw;
    if (!fg || !bg) return NaN;
    var l1 = relativeLuminance(fg);
    var l2 = relativeLuminance(bg);
    var hi = Math.max(l1, l2);
    var lo = Math.min(l1, l2);
    return (hi + 0.05) / (lo + 0.05);
  }

  function resolveTokenColor(doc, tokenOrColor) {
    if (typeof tokenOrColor === 'string' && tokenOrColor.startsWith('--')) {
      var val = getComputedStyle(doc.documentElement).getPropertyValue(tokenOrColor).trim();
      return parseCssColor(val);
    }
    return parseCssColor(tokenOrColor);
  }

  function checkTokenContrast(pairs, doc) {
    var d = doc || root.document;
    var failures = [];
    var results = [];
    for (var i = 0; i < pairs.length; i++) {
      var p = pairs[i];
      var min = typeof p.min === 'number' ? p.min : 4.5;
      var fg = resolveTokenColor(d, p.fg);
      var bg = resolveTokenColor(d, p.bg);
      var ratio = contrastRatio(fg, bg);
      var pass = Number.isFinite(ratio) && ratio >= min;
      var entry = {
        name: p.name || p.fg + ' on ' + p.bg,
        fg: p.fg,
        bg: p.bg,
        min: min,
        ratio: Number.isFinite(ratio) ? Math.round(ratio * 100) / 100 : null,
        pass: pass,
      };
      results.push(entry);
      if (!pass) failures.push(entry);
    }
    return { ok: failures.length === 0, results: results, failures: failures };
  }

  function checkLiveRegions(container, allowlistIds) {
    var el = container || root.document;
    var allowed = new Set(allowlistIds || []);
    var found = el.querySelectorAll('[aria-live], [role="status"], [role="alert"], [role="log"]');
    var unexpected = [];
    var ids = [];
    for (var i = 0; i < found.length; i++) {
      var node = found[i];
      var id = node.id || '';
      ids.push(id || node.tagName.toLowerCase());
      if (!id || !allowed.has(id)) {
        unexpected.push({
          id: id,
          tag: node.tagName.toLowerCase(),
          role: node.getAttribute('role'),
          ariaLive: node.getAttribute('aria-live'),
        });
      }
    }
    return { ok: unexpected.length === 0, ids: ids, unexpected: unexpected };
  }

  function installCspCounter(target) {
    var t = target || root.document;
    var violations = [];
    function onViolation(ev) {
      violations.push({
        effectiveDirective: ev.effectiveDirective || '',
        violatedDirective: ev.violatedDirective || '',
        blockedURI: ev.blockedURI || '',
      });
    }
    if (t && typeof t.addEventListener === 'function') {
      t.addEventListener('securitypolicyviolation', onViolation);
    }
    return {
      count: function () { return violations.length; },
      list: function () { return violations.slice(); },
      disconnect: function () {
        if (t && typeof t.removeEventListener === 'function') {
          t.removeEventListener('securitypolicyviolation', onViolation);
        }
      },
    };
  }

  function createMutationCounter(target, options) {
    var count = 0;
    var records = [];
    var obs = new MutationObserver(function (list) {
      count += list.length;
      for (var i = 0; i < list.length; i++) {
        records.push({
          type: list[i].type,
          added: list[i].addedNodes ? list[i].addedNodes.length : 0,
          removed: list[i].removedNodes ? list[i].removedNodes.length : 0,
          attributeName: list[i].attributeName || null,
        });
      }
    });
    if (target) {
      obs.observe(target, options || { childList: true, subtree: true, attributes: true });
    }
    return {
      count: function () { return count; },
      records: function () { return records.slice(); },
      reset: function () { count = 0; records.length = 0; },
      disconnect: function () { obs.disconnect(); },
    };
  }

  var PROFILES = {
    E: {
      name: 'Desktop (1440x900)',
      cdp: [
        { method: 'Emulation.setDeviceMetricsOverride', params: { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false } },
      ],
    },
    M: {
      name: 'Mobile (360x740, DPR 3, touch)',
      cdp: [
        { method: 'Emulation.setDeviceMetricsOverride', params: { width: 360, height: 740, deviceScaleFactor: 3, mobile: true } },
        { method: 'Emulation.setTouchEmulationEnabled', params: { enabled: true, maxTouchPoints: 5 } },
      ],
      optionalCpuThrottle: { method: 'Emulation.setCPUThrottlingRate', params: { rate: 4 } },
    },
    FC: {
      name: 'Forced colors',
      cdp: [
        { method: 'Emulation.setEmulatedMedia', params: { features: [{ name: 'forced-colors', value: 'active' }] } },
      ],
    },
    RM: {
      name: 'Reduced motion',
      cdp: [
        { method: 'Emulation.setEmulatedMedia', params: { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] } },
      ],
    },
    protanopia: {
      name: 'Protanopia',
      cdp: [
        { method: 'Emulation.setEmulatedVisionDeficiency', params: { type: 'protanopia' } },
      ],
    },
    achromatopsia: {
      name: 'Achromatopsia',
      cdp: [
        { method: 'Emulation.setEmulatedVisionDeficiency', params: { type: 'achromatopsia' } },
      ],
    },
    light: {
      name: 'Light theme',
      cdp: [
        { method: 'Emulation.setEmulatedMedia', params: { features: [{ name: 'prefers-color-scheme', value: 'light' }] } },
      ],
    },
    dark: {
      name: 'Dark theme',
      cdp: [
        { method: 'Emulation.setEmulatedMedia', params: { features: [{ name: 'prefers-color-scheme', value: 'dark' }] } },
      ],
    },
  };

  root.OnyxTestChecks = {
    parseCssColor: parseCssColor,
    relativeLuminance: relativeLuminance,
    contrastRatio: contrastRatio,
    checkTokenContrast: checkTokenContrast,
    checkLiveRegions: checkLiveRegions,
    installCspCounter: installCspCounter,
    createMutationCounter: createMutationCounter,
    PROFILES: PROFILES,
  };
})(globalThis);
