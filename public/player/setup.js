// The standalone replay engine expects these globals; no login/client/network code is loaded.
'use strict';
window.exports = window;
window.Config = { routes: { client: location.host + '/showdown', root: '', dex: '', users: '', replays: '' } };
