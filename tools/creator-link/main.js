'use strict';

const { start } = require('./server.cjs');
let session;

exports.load = async function () {
    if (session) return;
    session = await start(Editor);
    console.info('[MEngine Link] Ready for this project.');
};
exports.unload = async function () {
    const current = session;
    session = undefined;
    if (current) await current.close();
};
