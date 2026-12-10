(function (root) {
  'use strict';
  root.__ONYX_CHAT_NO_AUTO_CONNECT = true;
  try {
    localStorage.removeItem('onyx.ui.v1');
    localStorage.removeItem('onyx_theme');
  } catch (_) {}
})(globalThis);
