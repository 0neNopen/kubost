// Exercise the shipped client without opening a browser, socket or clipboard.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';

const read = name => readFileSync(new URL('../src/platform/qr_transfer/' + name, import.meta.url), 'utf8');
const html = read('mobile.html');
const limit = read('mobile.rs').match(/PAGE_SIZE: usize = (\d+)/)[1];
assert.equal(limit, '8');
const files = Array.from({length: 18}, (_, index) => ({
    index, name: 'Sample ' + index, size: 100 + index,
    category: index < 10 ? 'photo' : 'other',
    previewKind: index < 10 ? 'image' : 'none'
}));
class Element {
    constructor(tag) { this.tag = tag; }
    children = [];
    value = '';
    controlsBySelector = new Map();
    append(...items) { this.children.push(...items); }
    replaceChildren(...items) { this.children = items; }
    setAttribute(key, value) { this[key] = value; }
    scrollIntoView() {}
    showModal() { this.open = true; }
    close() { this.open = false; this.onclose(); }
    querySelectorAll() { return []; }
    querySelector(key) {
        if (!this.controlsBySelector.has(key)) this.controlsBySelector.set(key, new Element(key));
        return this.controlsBySelector.get(key);
    }
}
function client(items) {
    const ui = Object.fromEntries([...html.matchAll(/ id="(\w+)"/g)].map(m => [m[1], new Element(m[1])]));
    const script = html.split('<script>')[1].split('</script>')[0]
        .replace('__PAGE_SIZE__', limit).replace('__FILES__', JSON.stringify(items)).replace('__TOKEN__','test');
    runInNewContext(script, {
        document: {getElementById: id => ui[id], createElement: tag => new Element(tag)},
        TextEncoder,
        FormData: class {},
        XMLHttpRequest: class {
            upload = {};
            open(method) { assert.equal(method, 'POST'); }
            send() { ui.request = this; }
        }
    });
    return ui;
}
assert.equal(client([]).list.children.length, 0);
assert.equal(client(files.slice(0, 8)).search.hidden, true);
const ui = client(files);
assert.equal(ui.search.hidden, false);
assert.equal(ui.showing.textContent, 'Showing 1–8 of 18 files');
assert.deepEqual(ui.filters.children.map(c => c.textContent), ['All 18', 'Photos 10', 'Other 8']);
const [info, footer] = ui.list.children[0].children;
assert.equal(info.children[0].children[0].loading, 'lazy');
await info.children[0].onclick();
assert.equal(ui.modal.open, true);
assert.equal(ui.viewer.children[0].src, '/t/test/p/0');
assert.equal(footer.children[1].href, '/t/test/d/0');
assert.equal(footer.children[1].download, 'Sample 0');
ui.close.onclick();
assert.equal(ui.viewer.children.length, 0);
ui.next.onclick();
assert.equal(ui.list.children.length, 8);
ui.next.onclick();
assert.equal(ui.list.children.length, 2);
assert.equal(ui.next.disabled, true);
assert.equal(ui.list.children[0].children[1].children.length, 1);
ui.filters.children[1].onclick();
assert.equal(ui.page.textContent, 'Page 1 / 2');
ui.next.onclick();
assert.equal(ui.list.children.length, 2);
ui.search.value = 'sAmPlE 2';
ui.search.oninput();
assert.equal(ui.page.textContent, 'Page 1 / 1');
assert.equal(ui.pager.hidden, true);
assert.equal(ui.list.children.length, 1);
const event = {preventDefault() {}};
ui.pick.files = [{name: 'example', size: 104857601}];
ui.pick.onchange();
assert.equal(ui.send.querySelector('.primary').disabled, true);
ui.pick.files = files.slice(0, 2);
ui.pick.onchange();
assert.equal(ui.chosen.children.length, 2);
ui.send.onsubmit(event);
ui.request.upload.onprogress({lengthComputable:true, loaded:1048576, total:2097152});
assert.equal(ui.progress.value, 50);
assert.match(ui.send.querySelector('output').textContent, /50% · 1.0 MB/);
ui.request.status = 200;
ui.pick.files = [];
ui.request.onloadend();
assert.equal(ui.chosen.children.length, 0);
assert.equal(ui.send.querySelector('output').className, 'ok');
assert.equal(ui.search.value, 'sAmPlE 2');
ui.note.value = '€'.repeat(6000);
await ui.beam.onsubmit(event);
assert.match(ui.beam.querySelector('output').textContent, /16 KiB/);
console.log('PASS mobile client: 8/8/2 cards, category counts, resets, preview and download, upload progress, UTF-8 limit');
