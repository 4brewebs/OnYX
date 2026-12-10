(function (root) {
  'use strict';
  root.__ONYX_GRAPH_NO_AUTO_CONNECT = true;
  try {
    localStorage.removeItem('onyx.graph.v1');
    localStorage.setItem(
      'onyx.ui.v1',
      JSON.stringify({ v: 1, sidebar: true, panels: { plan: true }, graphView: 'lanes', extraKeep: 'ok' })
    );
  } catch (_) {}
})(globalThis);
