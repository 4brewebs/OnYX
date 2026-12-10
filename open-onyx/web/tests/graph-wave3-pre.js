(function (root) {
  'use strict';
  root.__ONYX_GRAPH_NO_AUTO_CONNECT = true;
  try {
    localStorage.setItem('onyx.graph.v1', JSON.stringify({ zoom: 'runs' }));
    localStorage.setItem(
      'onyx.ui.v1',
      JSON.stringify({ v: 1, sidebar: false, panels: {}, graphView: 'lanes' })
    );
  } catch (_) {}
})(globalThis);
