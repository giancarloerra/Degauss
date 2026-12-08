import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import vm from 'node:vm';

// Isolate the shared dropdown constructor. Real browser/device journeys cover
// DOM rendering; this models the native select's value/selection contract.
const source = readFileSync(new URL('../web/app.js', import.meta.url), 'utf8');
const start = source.indexOf('function select(');
const end = source.indexOf('\nfunction showError(', start);
assert.ok(start >= 0 && end > start);
const context = vm.createContext({
  el(tag, attrs, label) {
    if (tag === 'option') return { value: String(attrs.value), label };
    assert.equal(tag, 'select');
    return {
      options: [], selectedIndex: -1,
      append(option) {
        this.options.push(option);
        if (this.selectedIndex < 0) this.selectedIndex = 0;
      },
      get value() { return this.options[this.selectedIndex]?.value ?? ''; },
      set value(value) { this.selectedIndex = this.options.findIndex(option => option.value === String(value)); },
    };
  },
});
vm.runInContext(source.slice(start, end), context);

test('Core Updates initially shows all cores, sorted by latest build', () => {
  assert.equal(context.select([['all', 'All cores'], ['changed', "What's New"]]).value, 'all');
  assert.equal(context.select([['latest', 'Latest build'], ['name', 'Name']]).value, 'latest');
});
test('Explicit inherited, null and numeric selections retain their meaning', () => {
  const choices = [['', 'Follow global'], ['list', 'List']];
  assert.equal(context.select(choices, '').selectedIndex, 0);
  assert.equal(context.select(choices, null).selectedIndex, 0);
  assert.equal(context.select(choices, 'list').value, 'list');
  assert.equal(context.select([[0, 'Main'], [1, 'Alternate']], 1).value, '1');
});
test('Missing explicit selection is not silently replaced', () => {
  assert.equal(context.select([['list', 'List']], 'deleted').selectedIndex, -1);
});

function section(from, to) {
  const start = source.indexOf(from), end = source.indexOf(to, start);
  assert.ok(start >= 0 && end > start);
  return source.slice(start, end);
}

test('Stacked Split keeps the list full width when either divider moves', () => {
  const ctx = vm.createContext({});
  vm.runInContext(section('function layoutRectangles(', '\nasync function layoutEditor('), ctx);
  const rectangles = (template, x, y) => JSON.parse(JSON.stringify(ctx.layoutRectangles(template, x, y)));
  assert.deepEqual(rectangles('stacked-split', 25, 60), [[0, 0, 100, 60], [0, 60, 25, 40], [25, 60, 75, 40]]);
  assert.deepEqual(rectangles('stacked-split', 45, 30), [[0, 0, 100, 30], [0, 30, 45, 70], [45, 30, 55, 70]]);
  assert.deepEqual(rectangles('columns', 25, 60), [[0, 0, 25, 100], [25, 0, 75, 100]]);
  assert.deepEqual(rectangles('stacked', 25, 60), [[0, 0, 100, 60], [0, 60, 100, 40]]);
  assert.deepEqual(rectangles('split-right', 25, 60), [[0, 0, 25, 100], [25, 0, 75, 60], [25, 60, 75, 40]]);
  assert.deepEqual(rectangles('split-left', 25, 60), [[0, 0, 25, 60], [0, 60, 25, 40], [25, 0, 75, 100]]);
});

test('opening game Actions reads core choices once, without showing redundant or fixed-core pickers', async () => {
  for (const [eligible, choose_family, labels] of [[true,false,['Core Version']], [true,true,['Compatible core','Core Version']], [false,false,[]]]) {
    let replaced, calls = 0;
    const ctx = vm.createContext({
      el: () => ({ replaceWith: (...items) => { replaced = items; } }), button: label => label,
      modal() {}, $: () => ({ open:true, contains:() => true }),
      command: async (action, args) => { assert.equal(action,'core-choices'); assert.equal(args.game,'selected'); calls++; return { eligible,choose_family }; },
    });
    vm.runInContext(section('async function gameActions(', '\nasync function systemActions('),ctx);
    await ctx.gameActions({name:'Game',id:'selected',system:'NES'});
    assert.deepEqual(replaced,labels);
    assert.equal(calls,1);
  }
});

test('a missing saved game version stays visible and clearing it never writes the core family', async () => {
  let chooser, save, sent;
  const ctx=vm.createContext({
    select: (rows, initial) => (chooser=context.select(rows,initial)),
    field: () => ({}), notice: () => ({}), closeModal() {},
    formModal: (_title,_fields,submit) => { save=submit; },
    edit: async (action,values) => { sent={action,...values}; },
  });
  vm.runInContext(section('function gameCorePicker(', '\nasync function addFavorite('), ctx);
  ctx.gameCorePicker({system:'NES',id:'game'},{revision:'r', game_version:'missing', versions:[{id:'missing',label:'Missing (Unavailable)',available:false}]},true);
  assert.equal(chooser.value,'missing');
  assert.equal(chooser.options[1].disabled,true);
  chooser.value='';
  await save();
  assert.deepEqual(sent,{action:'game-core-version',revision:'r',system:'NES',game:'game',version:null});
});

test('web settings re-read the applied option before reporting a failed or incomplete Arcade check', async () => {
  for (const outcome of ['success', 'warning', 'failed']) {
    const events = [];
    let adjust;
    const node = () => ({ append() {}, setAttribute() {} });
    const context = vm.createContext({
      state: { epoch: 1 }, header() {}, $: node, el: node, scraperSettings() {}, controllersEditor() {},
      button(label, action) { if (label === '+') adjust = action; return node(); },
      command: async action => action === 'options' ? { pages: [{ key: 'library', items: [
        { id: 'HideMissingArcadeRoms', adjustable: true },
      ] }] } : (events.push(action), {}),
      edit: async () => ({ job: 1 }),
      waitJob: async () => { if (outcome === 'failed') throw new Error('index unavailable'); return { warnings: outcome === 'warning' ? 'index warning' : '' }; },
      applyState() { events.push('apply'); }, renderRoute() { events.push('render'); },
    });
    vm.runInContext(section('async function settingsPage(', '\nfunction optionEditor('), context);
    await context.settingsPage(1);
    if (outcome === 'success') await adjust();
    else await assert.rejects(adjust(), outcome === 'failed' ? /index unavailable/ : /index warning/);
    assert.deepEqual(events, ['state', 'apply', 'render']);
  }
});

test('A missing selected theme is visibly reported on the Themes page', async () => {
  const displayed = [];
  const context = vm.createContext({
    state: { epoch: 1 },
    command: async () => ({ revision: 'theme-revision', items: [], notices: ['Theme Amber did not load; using standard.'] }),
    header() {}, button() {}, el: () => ({}),
    notice: message => { displayed.push(message); return {}; },
    $: () => ({ append() {} }),
  });
  vm.runInContext(section('async function themesPage(', '\nasync function themeEditor('), context);
  await context.themesPage(1);
  assert.deepEqual(displayed, ['Theme Amber did not load; using standard.']);
});

test('An expired artwork-upload session closes its editor and returns to sign-in without retrying', async () => {
  for (const status of [401, 409]) {
    const elements = new Map([['editor', { open: true, dataset: { revision: 'revision' } }], ['login', { hidden: true }], ['shell', { hidden: false }], ['transport', {}], ['login-error', {}]]);
    let upload, requests = 0, closes = 0;
    const context = vm.createContext({
      $: id => elements.get(id), state: { csrf: 'session' }, location: { protocol: 'https:' }, AbortSignal,
      closeModal: () => { closes++; elements.get('editor').open = false; },
      input: () => ({ files: [{ size: 10, type: 'image/png' }] }),
      button: (label, run) => { upload = run; return {}; }, el: () => ({}), field: () => ({}),
      fetch: async () => { requests++; return { ok: false, status, json: async () => ({ error: { code: status === 401 ? 'auth' : 'conflict', message: 'Request refused' } }) }; },
      waitJob: () => assert.fail('Failed upload must not poll a job'), renderRoute: () => assert.fail('Failed upload must not repaint a success'),
    });
    vm.runInContext(section('function signedOut(', '\nfunction applyState('), context);
    vm.runInContext(section('function uploadControl(', '\nasync function gameData('), context);
    context.uploadControl('artwork-target');
    if (status === 401) {
      await upload();
      assert.equal(closes, 1); assert.equal(elements.get('login').hidden, false);
      assert.equal(elements.get('login-error').textContent, 'Request refused'); assert.equal(context.state.csrf, '');
    } else {
      await assert.rejects(upload(), error => error.code === 'conflict');
      assert.equal(closes, 0); assert.equal(elements.get('editor').open, true);
    }
    assert.equal(requests, 1);
  }
});

test('Random menu preserves folder or collection filters, distinguishes favourites, and opens details without launching', async () => {
  for (const scope of [{ folder: 'folder-id', query: { title: '1942', fields: { Genre: { Known: { key: 'shooter', label: 'Shooter' } } } } }, { query: { system: 'NES' } }]) {
    const calls = [], picks = [];
    let actions;
    const context = vm.createContext({
      button: (label, run) => ({ label, run }),
      modal: (title, ...buttons) => { assert.equal(title, 'Random'); actions = buttons; },
      closeModal() {},
      operation: async (action, value) => { calls.push({ action, value: JSON.parse(JSON.stringify(value)) }); return { items: [{ id: 'picked-game' }] }; },
      gameDetails: async item => picks.push(item.id),
    });
    vm.runInContext(section('function randomMenu(', '\nasync function coreChoices('), context);
    const menu = context.randomMenu(scope);
    assert.equal(menu.label, 'Random'); menu.run();
    assert.deepEqual(actions.map(action => action.label), ['Random Game', 'Random Favourite']);
    await actions[0].run(); await actions[1].run();
    assert.deepEqual(calls, [false, true].map(favorites_only => ({ action: 'random', value: { ...scope, favorites_only } })));
    assert.deepEqual(picks, ['picked-game', 'picked-game']);
  }
  assert.ok(section('async function browsePage(', '\nfunction filterPanel(').includes('randomMenu({ folder: data.folder'));
  assert.ok(section('async function explorePage(', '\nasync function gameDetails(').includes('randomMenu({ query })'));
});

test('Browser view changes redraw connected pages without changing native settings or fetching lists', () => {
  let paints = 0;
  const context = vm.createContext({ state: { webView: 'grid', browsers: [{ root: { isConnected: true }, paint: () => paints++ }, { root: { isConnected: false }, paint: () => assert.fail('Detached page') }] } });
  vm.runInContext(section('function setWebView(', '\nfunction paginate('), context);
  for (const mode of ['list', 'details', 'gallery', 'carousel', 'grid']) {
    context.setWebView(mode); assert.equal(context.state.webView, mode);
  }
  assert.equal(paints, 5);
  assert.equal(context.state.browsers.length, 1);
  assert.throws(() => context.setWebView('native-custom-layout'), /Unknown browser view/);
  assert.ok(!source.includes('Choose layout'));
  assert.ok(source.includes('Change MiSTer layout'));
});

test('CRT image state toggles only the browser CSS class and never replaces images', () => {
  const toggles = [];
  const context = vm.createContext({
    state: {}, $: () => null,
    document: { documentElement: { classList: { toggle: (...args) => toggles.push(args) } } },
  });
  vm.runInContext(section('function applyState(', '\nasync function connected('), context);
  context.applyState({ crt_images: true });
  context.applyState({ crt_images: false });
  context.applyState({ locked: true });
  assert.deepEqual(toggles, [['crt-images', true], ['crt-images', false]]);
  assert.equal(context.state.locked, true);
  const css = readFileSync(new URL('../web/style.css', import.meta.url), 'utf8');
  assert.ok(css.includes('.crt-images :is(.web-image,.home-link,.theme-wordmark)'));
  assert.ok(!css.includes('.crt-images img'));
});
function navigationContext() {
  const elements = new Map();
  const $ = id => {
    if (!elements.has(id)) elements.set(id, {
      textContent: '', hidden: false, attrs: {}, children: [],
      classList: { remove() {} },
      replaceChildren(...children) { this.children = children; },
      setAttribute(key, value) { this.attrs[key] = value; },
      removeAttribute(key) { delete this.attrs[key]; },
    });
    return elements.get(id);
  };
  const context = vm.createContext({
    $, elements, state: { csrf: 'session', epoch: 0 },
    location: { hash: '#home' }, document: { querySelectorAll: () => [] },
    el: (tag, attrs = {}, ...children) => ({ tag, attrs, children: children.flat(Infinity) }),
  });
  vm.runInContext(section('function routeHref(', '\nfunction detailText('), context);
  vm.runInContext(section('function progressText(', '\nasync function waitJob('), context);
  return context;
}
test('Breadcrumbs link real ancestor routes and identify the current folder', () => {
  const context = navigationContext();
  context.breadcrumbs([{ name: 'Consoles', page: 'library', data: { category: 'Console' } }, { name: 'NES', page: 'browse', data: { system: 'NES' } }]);
  const rows = context.$('breadcrumb').children[0].children;
  assert.equal(rows[0].children[0].attrs.href, '#home');
  assert.equal(rows[1].children[0].attrs.href, '#library/' + encodeURIComponent(JSON.stringify({ category: 'Console' })));
  assert.equal(rows[2].children[0].attrs['aria-current'], 'page');
  assert.equal(rows[2].children[0].children[0], 'NES');
});
test('Single-system Home categories open games, with Favourites controls only in Favourites', async () => {
  const context = navigationContext();
  const systems = [{ system: 'Arcade', category: 'Arcade' }, { system: 'Favorites', category: 'Favorites' }, { system: 'NES', category: 'Console' }, { system: 'SNES', category: 'Console' }];
  context.command = async () => ({ items: systems });
  context.browsePage = route => route.system;
  vm.runInContext(section('async function libraryPage(', '\nasync function browsePage('), context);
  assert.equal(await context.libraryPage({ category: 'Arcade' }, 0), 'Arcade');
  assert.equal(await context.libraryPage({ category: 'Favorites' }, 0), 'Favorites');
  assert.equal(context.categorySystems(systems, 'Console').length, 2);
  assert.equal(context.isFavorites(systems[0]), false);
  assert.equal(context.isFavorites(systems[1]), true);
  assert.equal(context.isFavorites({ category: 'Favourites' }), true);
});
test('Favourites art follows the real destination: custom image, then a heart for containers only', () => {
  const c=navigationContext();c.state.systems=[{system:'Favorites',category:'Favorites'}];
  c.image=(path,cls,optional)=>path || (optional ? null : 'No artwork');
  for(const item of [{destination:{page:'category',category:'Favorites'}},{system:'Favorites',category:'Favorites'},{destination:{page:'browse',system:'Favorites'}},{kind:'folder',system:'Favorites'}]){
    assert.equal(c.entryArt(item).children[0],'♥');
    assert.equal(c.entryArt({...item,image:'/chosen-image'}),'/chosen-image');
  }
  for(const item of [{kind:'game',system:'Favorites',favorite:true},{kind:'folder',name:'Favorites',destination:{page:'home',folder:'abc'}},{system:'NES',category:'Console'},{kind:'game',destination:{page:'game',system:'Favorites'}}])assert.equal(c.entryArt(item),'No artwork');
});
test('Library progress keeps an explicit Reading label, including bare source names', () => {
  const context = navigationContext();
  assert.equal(context.progressText('NES · 420 games', 'Reading'), 'Reading: NES · 420 games');
  assert.equal(context.progressText('', 'Reading'), 'Reading…');
  assert.equal(context.progressText('Saving artwork'), 'Working: Saving artwork');
  assert.equal(context.progressText('Reading library', 'Reading'), 'Reading library');
});
test('Play history is an Explore filter, never a Discover control, and preserves unrelated search criteria', () => {
  let choices,sel,initial,result;
  const ctx=vm.createContext({structuredClone,select:(o,i)=>{choices=Array.from(o,p=>Array.from(p));initial=i;return sel={value:i};},field:()=>({}),button:()=>({}),el:()=>({append(){}})});
  vm.runInContext(section('function filterPanel(', '\nasync function explorePage('),ctx);
  ctx.filterPanel({}, {title:'racer',unplayed:true}, x=>result=x, true);
  assert.deepEqual(choices,[['all','All games'],['played','Played'],['unplayed','Unplayed']]);
  assert.equal(initial,'unplayed');sel.value='played';sel.onchange();assert.equal(result.play_history,'played');assert.equal(result.title,'racer');assert.ok(!('unplayed' in result));
  sel.value='all';sel.onchange();assert.ok(!('play_history' in result));
  assert.doesNotMatch(section('async function aiGuidesPage(', '\nasync function aiGuideAction('),/Unplayed only|play-history-filter|aiUnplayed/);
});
test('Long-running progress stays visible inside an editor and returns to the page on close', () => {
  const context = navigationContext();
  vm.runInContext(section('function placeJobs(', '\nasync function formModal('), context);
  const row = {};
  context.state.jobs = new Map([[1, row]]);
  let destination;
  context.$('editor-body').prepend = value => { assert.equal(value, row); destination = 'editor'; };
  context.$('jobs').prepend = value => { assert.equal(value, row); destination = 'page'; };
  context.$('editor').open = true; context.placeJobs();
  assert.equal(destination, 'editor');
  context.$('editor').open = false; context.placeJobs();
  assert.equal(destination, 'page');
});
test('Navigation visibly loads before an async page and clears the state on success or failure', async () => {
  const context = navigationContext();
  vm.runInContext(section('async function renderRoute(', "\ndocument.querySelectorAll('.home-link')"), context);
  let finish;
  context.homePage = () => new Promise(resolve => { finish = resolve; });
  context.remotePage = () => {};
  context.showError = error => { context.error = error; };
  const pending = context.renderRoute();
  assert.equal(context.$('page-loading').hidden, false);
  assert.equal(context.$('page-loading').textContent, 'Loading Home…');
  assert.equal(context.$('page').attrs['aria-busy'], 'true');
  finish(); await pending;
  assert.equal(context.$('page-loading').hidden, true);
  assert.equal(context.$('page').attrs['aria-busy'], undefined);
  context.homePage = async () => { throw new Error('Read failed'); };
  await context.renderRoute();
  assert.equal(context.error.message, 'Read failed');
  assert.equal(context.$('page-loading').hidden, true);
});
test('Both logos link Home and Collections describes its Explore action', () => {
  const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
  assert.equal((html.match(/href="#home" aria-label="Degauss Home"/g) || []).length, 2);
  assert.ok(source.includes("button('Explore games to create or edit'"));
  assert.ok(!section('async function libraryPage(', '\nasync function browsePage(').includes('favoriteFolders'));
});

test('Pagination keeps Previous/count/Next above page and letter jumps, preserving filtered offsets and empty results', () => {
  const context = vm.createContext({
    button: (label, run) => ({ label, run }), field: (label, node) => ({ label, node }),
    select: (choices, value) => ({ choices, value: String(value) }),
    el: (tag, attrs, ...children) => ({ tag, attrs, children }),
  });
  vm.runInContext(section('function paginate(', '\nfunction notices('), context);
  const offsets = [];
  const result = context.paginate({ total: 125, offset: 0, limit: 60, letters: [{ letter: 'Z', offset: 124 }] }, offset => offsets.push(offset));
  const [navigation, jumps] = result.children;
  assert.equal(navigation.attrs.class, 'pagination-navigation');
  assert.equal(jumps.attrs.class, 'pagination-jumps');
  assert.equal(navigation.children[0].label, 'Previous');
  assert.equal(navigation.children[1].children[0], '1–60 / 125');
  assert.equal(navigation.children[2].label, 'Next');
  assert.deepEqual(Array.from(jumps.children, entry => entry.label), ['Page', 'Letter']);
  const page = jumps.children[0].node, letter = jumps.children[1].node;
  assert.deepEqual(Array.from(page.choices, pair => Array.from(pair)), [['', 'Jump to page'], [0, '1'], [60, '2'], [120, '3']]);
  page.value = '120'; page.onchange(); letter.value = '124'; letter.onchange();
  assert.deepEqual(offsets, [120, 124]);
  const empty = context.paginate({ total: 0, offset: 0, limit: 60, letters: [] }, () => assert.fail());
  assert.ok(empty.children[0].children[0].disabled && empty.children[0].children[2].disabled);
  assert.equal(empty.children[0].children[1].children[0], '0 entries');
  assert.ok(empty.children[1].children[0].node.disabled && empty.children[1].children[1].node.disabled);
  const letters = context.letterOffsets([{ name: 'Zoo' }, { name: 'alpha' }, { name: 'Apple' }, { name: '!Other' }, { name: '1941' }]);
  assert.equal(JSON.stringify(letters), JSON.stringify([{ letter: '#', offset: 3 }, { letter: '1', offset: 4 }, { letter: 'A', offset: 1 }, { letter: 'Z', offset: 0 }]));
});

test('Existing completion events wake job reads without waiting for the poll timer', async () => {
  let timer, cleared = false;
  const context = vm.createContext({ state: { jobSignals: new Map() }, setTimeout: fn => { timer = fn; return 1; }, clearTimeout: id => { assert.equal(id, 1); cleared = true; } });
  vm.runInContext(section('function jobChanged(', '\nasync function waitJob('), context);
  const signal = { changed: false, wake: null }; context.state.jobSignals.set(7, signal);
  const pending = context.pauseJob(signal);
  context.jobChanged(7); await pending;
  assert.ok(cleared); assert.equal(signal.wake, null);
  // A completion arriving during the HTTP read must also avoid the timer.
  timer = null; await context.pauseJob(signal); assert.equal(timer, null);
  signal.changed = false; const progress = context.pauseJob(signal); timer(); await progress;
});

test('Game click immediately opens real selected data, and a completed read never reopens a closed dialog', async () => {
  const context = navigationContext(); let complete;
  context.operation = () => new Promise(resolve => { complete = resolve; });
  context.image = path => ({ image: path }); context.detailText = details => details?.desc || '';
  context.button = (label, run) => ({ label, run });
  context.el = (tag, attrs = {}, ...children) => ({ tag, attrs, children, removeAttribute(name) { delete this.attrs[name]; } });
  context.modal = (name, content) => { context.shown = { name, content }; context.$('editor').open = true; };
  context.$('editor-body').contains = node => node === context.shown.content;
  vm.runInContext(section('async function gameDetails(', '\nasync function gameActions('), context);
  const pending = context.gameDetails({ id: 'game', name: 'Actual game', image: '/art', details: { desc: 'Actual excerpt' } });
  assert.equal(context.shown.name, 'Actual game');
  assert.equal(context.shown.content.attrs['aria-busy'], 'true');
  assert.equal(context.shown.content.children[1].children.at(-1).children[0].label, 'Launch');
  assert.doesNotMatch(JSON.stringify(context.shown.content),/Reading full game information|No game information/);
  context.$('editor').open = false;
  complete({ name: 'Full game', details: { desc: 'Full text' }, revision: 'new' }); await pending;
  assert.equal(context.$('editor').open, false);
  assert.equal(context.shown.content.attrs['aria-busy'], undefined);
});

test('a game without preview metadata shows the empty message only after the completed read', async () => {
  const ctx=navigationContext(), editor=ctx.$('editor'),body=ctx.$('editor-body'); let finish, shown=[];
  ctx.el=(tag,attrs,...children)=>({tag,children,removeAttribute(){}});
  ctx.button=label=>({label});ctx.image=()=>null;ctx.notices=()=>null;
  ctx.modal=(_, ...nodes)=>{shown=nodes;editor.open=true;};body.contains=node=>shown.includes(node);
  ctx.operation=()=>new Promise(resolve=>{finish=resolve;});
  vm.runInContext(section('function detailText(', '\nfunction renderTiles('),ctx);
  vm.runInContext(section('async function gameDetails(', '\nasync function gameActions('),ctx);
  const loading=ctx.gameDetails({id:'x',name:'Selected',guideNote:'Why try this'});
  assert.doesNotMatch(JSON.stringify(shown),/No game information|Reading library|Reading full game/);
  assert.match(JSON.stringify(shown),/Why try this/);
  finish({name:'Selected',details:{desc:''},favorite:false});await loading;
  assert.match(JSON.stringify(shown),/No game information in the selected data source/);
});

test('game information gets one cancellable status only if the first job poll is still running', async () => {
  for (const slow of [false,true]) {
    const labels=[],responses=slow?[{state:'running',message:'Reading game information',cancellable:true}]:[];
    responses.push({state:'complete',result:{name:'Game'}});
    const ctx=vm.createContext({state:{jobs:new Map(),jobSignals:new Map()},button:()=>({}),
      el:(tag,attrs,text)=>({tag,textContent:text,append(){},remove(){}}),
      placeJobs:()=>labels.push('shown'),command:async()=>responses.shift(),pauseJob:async()=>{},
      progressText:(s,verb)=>s||verb});
    vm.runInContext(section('async function waitJob(', '\nfunction signedOut('),ctx);
    assert.equal((await ctx.waitJob(1,'Reading game information',true)).name,'Game');
    assert.equal(labels.length,slow?1:0);
    assert.equal(ctx.state.jobs.size,0);
  }
});

test('Explore similar uses the completed game detail, sends once on click only and opens standard guide results', async () => {
  const question = 'Explore games like Asteroids in this library, and explain the connections.';
  for (const mode of ['available','unavailable','already-on-guide','dismissed','error']) {
    const ctx=navigationContext(), editor=ctx.$('editor'), body=ctx.$('editor-body');
    const buttons=new Map(), sent=[], destinations=[];
    let finishRead, finishAction, failAction, renders=0;
    ctx.state.route={page:mode==='already-on-guide'?'ai-guides':'browse',results:mode==='already-on-guide'};
    ctx.state.epoch=4; ctx.location.hash=mode==='already-on-guide'?'#ai-guides/results':'#browse';
    ctx.image=()=>null;ctx.notices=()=>null;ctx.detailText=()=>'';
    ctx.el=(tag,attrs={},...children)=>({tag,attrs,children,removeAttribute(name){delete this.attrs[name];}});
    ctx.button=(label,run)=>{buttons.set(label,run);return {label};};
    ctx.modal=(_,...children)=>{editor.open=true;body.lastElementChild=children.at(-1);};
    body.contains=node=>body.lastElementChild===node;
    ctx.closeModal=()=>{editor.open=false;};
    ctx.renderRoute=async()=>{renders++;};
    ctx.go=(page,options)=>destinations.push([page,options.results]);
    ctx.operation=(action,{id})=>{assert.equal(action,'game');assert.equal(id,'chosen');return new Promise(r=>{finishRead=r;});};
    ctx.command=(name,args)=>{sent.push([name,JSON.parse(JSON.stringify(args))]);return new Promise((resolve,reject)=>{finishAction=resolve;failAction=reject;});};
    vm.runInContext(section('async function gameDetails(', '\nasync function gameActions('),ctx);
    vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
    const pending=ctx.gameDetails({id:'chosen',name:'Local display label',favorite:true,similar_question:'stale from a previous lookup'});
    assert.equal(buttons.has('Explore similar'),false,'do not use the provisional display name');
    finishRead({id:'chosen',name:'Asteroids',favorite:true,...(mode==='unavailable'?{}:{similar_question:question})});
    await pending;
    assert.equal(sent.length,0,'opening Game Information must not contact the provider');
    assert.equal(buttons.has('Explore similar'),mode!=='unavailable');
    if(mode==='unavailable')continue;
    const clicked=buttons.get('Explore similar')();
    assert.deepEqual(sent,[['ai-generate',{question}]],'send the backend question verbatim through the ordinary full-catalogue action');
    if(mode==='dismissed')body.lastElementChild={otherDialog:true};
    if(mode==='error'){failAction(new Error('Set the OpenAI API key'));await assert.rejects(clicked,/Set the OpenAI API key/);}
    else {finishAction({started:true});await clicked;}
    assert.equal(editor.open,mode==='dismissed'||mode==='error');
    assert.deepEqual(destinations,mode==='available'?[['ai-guides',true]]:[]);
    assert.equal(renders,Number(mode==='already-on-guide'));
  }
});

test('Preview adjustments retain images, and favourite edits use their returned folder list', async () => {
  const themePaint = section('  const paint = () => {\n    for (const [key, control] of Object.entries(colors))', '\n  for (const control of [...Object.values(colors)');
  assert.ok(!themePaint.includes('image(') && !themePaint.includes('replaceChildren'));
  const layout = section('async function layoutEditor(', '\nasync function themesPage(');
  assert.ok(layout.includes('columns.oninput = updatePositions; rows.oninput = updatePositions'));
  const context = navigationContext();
  context.button = (label, run) => ({ label, run }); context.modal = (...args) => { context.dialog = args; };
  context.command = async () => assert.fail('Already refreshed folder list must not be fetched again');
  vm.runInContext(section('async function favoriteFolders(', '\nasync function folderOptions('), context);
  await context.favoriteFolders({ items: [{ id: '', name: 'Root' }] });
  assert.equal(context.dialog[0], 'Favourites folders');
});

test('guide setup never offers key entry over HTTP; HTTPS saves only the confirmed provider key', async () => {
  for (const protocol of ['http:', 'https:']) {
    const controls = new Map(), fields = new Map(), requests = [];
    let submit;
    const ctx = vm.createContext({
      state:{epoch:1}, location:{protocol}, $:()=>({append(){}}), header(){}, notice(){}, closeModal(){}, renderRoute(){},
      select:(_,initial)=>({value:initial}), field:(label,node)=>(fields.set(label,node),node), input:(_,type)=>({type}),
      button:(label,fn)=>(controls.set(label,fn),{}),
      formModal:(_,__,fn)=>{ submit=fn; },
      command:async(action,args)=>{requests.push({action,args});return {enabled:true,provider:'OpenAi',configured:false,revision:'r',key_revision:'key-edit'};},
    });
    vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('), ctx);
    await ctx.aiGuidesPage({setup:true},1);
    assert.equal(controls.has('Set API key'), protocol === 'https:');
    if (protocol === 'http:') continue;
    fields.get('Provider').value='Claude';
    controls.get('Set API key')();
    const secret=fields.get('Provider API key');
    assert.equal(secret.type,'password');
    secret.value='local-unit-value';
    const consent=[...fields.values()].find(node=>node.type==='checkbox');
    assert.ok(consent.required);
    consent.checked=true;
    await submit();
    assert.equal(secret.value,'');
    assert.equal(requests.at(-1).action,'ai-key');
    assert.equal(requests.at(-1).args.key,'local-unit-value');
    assert.equal(requests.at(-1).args.provider,'Claude');
    assert.equal(requests.at(-1).args.revision,'key-edit');
    assert.equal(requests.at(-1).args.accept_card_storage,true);
  }
});

test('a catalogue reply cannot reopen or repaint an editor that replaced it', async () => {
  const editor={open:true}, renders=[], commands=[];
  let resolveReply, timer, content;
  const ctx=vm.createContext({
    $:()=>editor, el:()=>({isConnected:false, replaceChildren(...nodes){renders.push(nodes);}}),
    notice:s=>s, button:(label,run)=>({label,run}), modal:(_,node)=>{content=node;node.isConnected=true;},
    setTimeout:fn=>{timer=fn;}, command:name=>{commands.push(name);return new Promise(r=>{resolveReply=r;});}
  });
  vm.runInContext(section('async function checkCatalogue(', '\nfunction optionEditor('),ctx);
  const run=ctx.checkCatalogue(); resolveReply({busy:true,status:'Checking'});
  await new Promise(r=>setImmediate(r)); timer(); await new Promise(r=>setImmediate(r));
  assert.deepEqual(commands,['catalogue-check','catalogue-status']);
  content.isConnected=false;
  resolveReply({busy:false,status:'Available',catalogue_revision:2,changed:[]}); await run;
  assert.equal(renders.length,2);
  assert.equal(renders.at(-1)[0],'Checking');
});

test('catalogue installation keeps the legacy numeric wire value and does not round a large revision', async () => {
  for (const [revision,exact] of [[2026112801,undefined],[Number('9007199254740993'),'9007199254740993']]) {
    const editor={open:true};const requests=[];let install;
    const ctx=vm.createContext({$:()=>editor,el:()=>({isConnected:false,replaceChildren(){}}),
      modal:(_,body)=>{body.isConnected=true;},notice:s=>s,button:(label,run)=>{if(label==='Install')install=run;return {label};},
      command:async (name,args)=>{requests.push([name,args]);return name==='catalogue-check'?{busy:false,status:'Available',catalogue_revision:revision,catalogue_revision_exact:exact}:{busy:false,status:'Done'};}});
    vm.runInContext(section('async function checkCatalogue(', '\nfunction optionEditor('),ctx);
    await ctx.checkCatalogue();await install();
    assert.equal(requests[1][0],'catalogue-install');
    assert.equal(requests[1][1].revision,exact ?? revision);
  }
});

test('a completed guide save leaves a newer prompt editor and its draft open', async () => {
  const controls=new Map(), editor={open:false}, body={lastElementChild:null};
  let settle,submit,refreshes=0;
  const ctx=vm.createContext({
    state:{epoch:2},location:{protocol:'https:',hash:'#ai-guides'},
    $:id=>id==='editor'?editor:id==='editor-body'?body:{append(){}},
    header(){},notice(){},field(){},el:()=>({append(){}}),input:()=>({value:'fresh',required:true}),
    select:()=>({value:'search'}),button:(label,fn)=>(controls.set(label,fn),{}),
    formModal:(_,__,fn)=>{submit=fn;editor.open=true;body.lastElementChild={};},
    closeModal:()=>{editor.open=false;},renderRoute:()=>{refreshes++;},
    command:action=>action==='ai-guides'?Promise.resolve({enabled:true,builtins:[],prompts:[]}):new Promise(r=>{settle=r;})
  });
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  await ctx.aiGuidesPage({},2); controls.get('New custom prompt')();
  const save=submit();body.lastElementChild={draft:'keep my new draft'};
  settle({saved:true});await save;
  assert.equal(editor.open,true);assert.equal(body.lastElementChild.draft,'keep my new draft');assert.equal(refreshes,0);
});

test('guide progress polling cannot hide a pending cancellation failure', async () => {
  const controls=new Map(),timers=new Map();let next=0,reject,refreshes=0;
  const ctx=vm.createContext({
    state:{epoch:2,csrf:'test'},location:{hash:'#ai-guides'},$:(id)=>id==='editor'?{open:false}:{append(){}},
    header(){},notice:s=>({textContent:s,setAttribute(){}}),button:(label,run)=>(controls.set(label,run),{}),
    renderRoute:()=>{refreshes++;},setTimeout:fn=>(timers.set(++next,fn),next),clearTimeout:id=>timers.delete(id),
    command:action=>action==='ai-guides'?Promise.resolve({enabled:true,busy:true}):new Promise((_,bad)=>{reject=bad;})
  });
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  await ctx.aiGuidesPage({},2);assert.equal(timers.size,1);
  const cancel=controls.get('Cancel')();assert.equal(timers.size,0);
  reject(new Error('Cancellation failed'));await assert.rejects(cancel,/Cancellation failed/);
  assert.equal(refreshes,0);assert.equal(timers.size,1);
});

test('guide status failures retain Cancel, retry a read once, and never regenerate', async () => {
  const controls=new Map(), timers=[], calls=[], line={setAttribute(k,v){this[k]=v;}};let seen;
  const ctx=vm.createContext({
    state:{epoch:1,csrf:'test'},location:{hash:'#ai-guides'},$:(id)=>id==='editor'?{open:false}:{append(...nodes){seen=nodes;}},
    header(){},notice:s=>Object.assign(line,{textContent:s}),button:(label,run)=>{const b={label,run};controls.set(label,b);return b;},
    setTimeout:fn=>(timers.push(fn),1),clearTimeout(){},
    command:async name=>{calls.push(name);if(calls.length===1)return {enabled:true,busy:true};throw new Error('Service unavailable');}
  });
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  await ctx.aiGuidesPage({},1);await timers.shift()();await timers.shift()();
  assert.equal(timers.length,0);assert.match(line.textContent,/status unavailable.*Service unavailable/);
  assert.equal(line.role,'status','Guide progress and read errors are announced without moving focus');
  assert.ok(seen.includes(controls.get('Cancel')));assert.equal(controls.get('Check status').hidden,false);
  assert.deepEqual(calls,['ai-guides','ai-guides','ai-guides']);
});

test('Discover reports a failed optional cache write without replacing the real consent or its controls', async () => {
  const rendered=[];
  const ctx=vm.createContext({state:{epoch:1},location:{hash:'#ai-guides'},$:()=>({append:(...items)=>rendered.push(...items)}),
    header(){},notice:text=>text,button:label=>label});
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  const confirm='10 titles. Confirm?', warning='Search list not saved: No space left on device. Indexed games are still available.';
  await ctx.aiGuidesPage({},1,{enabled:true,confirm,web_controls:true,warnings:[warning]});
  assert.deepEqual(rendered,[warning,confirm,'Read whole catalogue','Back']);
  rendered.length=0;
  await ctx.aiGuidesPage({},1,{enabled:true,confirm,web_controls:true});
  assert.deepEqual(rendered,[confirm,'Read whole catalogue','Back'],'older servers need no warnings field');
});

test('Native-owned Discover confirmations remain readable without offering unusable browser controls', async () => {
  const labels=[], timers=[];let line;
  const ctx=vm.createContext({state:{epoch:1,csrf:'test'},location:{hash:'#ai-guides'},
    $:()=>({append(){}}), header(){},notice:text=>(line={textContent:text,setAttribute(){}}),
    button:label=>{labels.push(label);return {label};},setTimeout:cb=>(timers.push(cb),1),clearTimeout(){}});
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  await ctx.aiGuidesPage({},1,{enabled:true,confirm:'Share with Claude?',web_controls:false,operation_id:'native'});
  assert.match(line.textContent,/Share with Claude\?.*MiSTer/);
  assert.ok(!labels.includes('Cancel') && !labels.includes('Back') && !labels.includes('Read whole catalogue'));
  assert.equal(timers.length,1);
});

test('Home suppresses sidebar destinations, never same-named games or folders or an intentionally filed link', () => {
  const html=readFileSync(new URL('../web/index.html',import.meta.url),'utf8');
  assert.match(html,/data-home-category="Explore with AI"[^>]*>Discover with AI<\/a>/,'the visible rename must keep the original category identity for saved shortcuts');
  const nav=[...html.matchAll(/<a[^>]*href="(#[^"]+)"[^>]*data-home-category="([^"]+)"[^>]*>/g)]
    .map(([,hash,homeCategory])=>({hash,dataset:{homeCategory}}));
  const ctx=vm.createContext({$:()=>({querySelectorAll:()=>nav})});
  vm.runInContext(section('function homeNavLink(', '\nasync function openHomeItem('),ctx);
  const category=name=>({destination:{page:'category',category:name}});
  assert.deepEqual(nav.map(l=>l.dataset.homeCategory),['Explore Games','Explore with AI','Last Played','Core Updates','Cores','Scripts','Attract Mode']);
  for(const link of nav){
    assert.equal(ctx.webHomeVisible(category(link.dataset.homeCategory),null),false);
    assert.equal(ctx.webHomeVisible(category(link.dataset.homeCategory),'personal-folder'),true);
    assert.equal(ctx.webHomeVisible({name:link.dataset.homeCategory,destination:{page:'game'}},null),true);
  }
  for(const name of ['Arcade','Console','Computer','Favorites'])assert.equal(ctx.webHomeVisible(category(name),null),true);
  assert.equal(ctx.homeNavLink(category('Attract Mode')).hash,'#remote');
  assert.doesNotMatch(section('async function openHomeItem(', '\nasync function homePage('),/command\('attract'\)/,'opening a Home entry must not operate the physical display');
  assert.match(source.slice(source.indexOf('function remotePage(')), /button\('Start Attract Mode', \(\) => command\('attract'\)\)/);
  assert.equal(ctx.webHomeVisible({destination:{page:'explore',collection:'fighting'}},null),true);
  assert.equal(ctx.webHomeVisible({...category('Arcade'),hidden:true},null),false);
  assert.ok(section('async function homePage(', '\nasync function ').includes('if (!editMode)'));
});

test('AI guide artwork never reserves a missing box; other lists retain their artwork diagnostics', () => {
  const ctx=vm.createContext({el(tag,attrs,...children){return {tag,attrs,children,addEventListener(_,fn){this.fail=fn;},remove(){this.removed=true;},replaceWith(n){this.replacement=n;}};}});
  vm.runInContext(section('function image(', '\nasync function request('),ctx);
  assert.equal(ctx.image(null,'',true),null);
  // Removing the frame is insufficient if an artless card still stretches to its neighbour's height.
  const css=readFileSync(new URL('../web/style.css',import.meta.url),'utf8');
  assert.match(css,/\.guide-results\s*>\s*\.grid\s*>\s*\.tile:not\(:has\(\.web-image\)\)\s*\{[^}]*align-self:\s*start\b/);
  for(const optional of [true,false]){
    const frame=ctx.image('/api/v1/media/id','',optional);const img=frame.children[0];
    assert.equal(img.attrs.src,'/api/v1/media/id');img.fail();
    if(optional) assert.equal(frame.removed,true);
    else assert.equal(frame.replacement.children[0],'Artwork could not be loaded');
  }
});

test('the approved catalogue estimate and the single server-owned Lucky brief are passed to the correct commands', async () => {
  const buttons=new Map(), calls=[], choices=[];
  const ctx=vm.createContext({state:{epoch:3},location:{hash:'#ai-guides'},$:id=>id==='editor'?{open:false}:{append(){}},
    header(){},notice(){},field(){},select:opts=>{choices.push(...opts);return {value:'search'};},
    button:(name,fn)=>(buttons.set(name,fn),{}),el:()=>({append(){}}),renderRoute(){},go(){},
    command:async (name,args)=>calls.push([name,args])});
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  await ctx.aiGuidesPage({},3,{enabled:true,confirm:'Two paid requests',estimate_id:'17',operation_id:'17'});
  await buttons.get('Read whole catalogue')();
  assert.equal(calls[0][0],'ai-confirm');assert.equal(calls[0][1].estimate_id,'17');
  await buttons.get('Back')();assert.equal(calls[1][0],'ai-cancel');assert.equal(calls[1][1].operation_id,'17');
  await ctx.aiGuidesPage({},3,{enabled:true,lucky_prompt:'The server’s exact brief',builtins:[],prompts:[]});
  await buttons.get('I’m Feeling Lucky')();
  assert.equal(calls[2][1].question,'The server’s exact brief');assert.deepEqual(Object.keys(calls[2][1]),['question']);
  assert.deepEqual(choices,[],'the full catalogue does not need a search-mode selector');
  await buttons.get('I’m Feeling Lucky')();assert.equal(calls[3][0],'ai-generate');assert.equal(calls[3][1].question,calls[2][1].question,'selecting it twice is not Ask again');
});

test('Ask again belongs to the displayed answer, never runs on open, and is absent for a legacy result', async () => {
  for(const id of [undefined,'this-answer']) {
    const controls=new Map(), calls=[], headings=[];
    const ctx=vm.createContext({state:{epoch:2},$:()=>({append(){}}), header:(title,...buttons)=>headings.push(buttons.filter(Boolean).map(b=>b.label)),
      button:(label,run)=>{const b={label,run};controls.set(label,b);return b;},breadcrumbs(){}, el(){return {};},
      renderBrowser:()=>({classList:{add(){}}}),gameDetails(){},gameActions(){},chooseView(){},go(){},
      aiGuideAction:(_r,_e,n,args)=>calls.push([n,args.answer_id])});
    vm.runInContext(section('async function aiGuidesPage(', '\nasync function aiGuideAction('),ctx);
    await ctx.aiGuidesPage({results:true},2,{enabled:true,guide:{title:'Chosen games',intro:'Try these',games:[],ask_again_id:id}});
    assert.equal(calls.length,0);assert.equal(controls.has('Ask again'),Boolean(id));
    assert.ok(controls.has('Change MiSTer layout'),'legacy answers keep their ordinary empty-view controls');
    if(id){assert.deepEqual(headings.at(-1).slice(0,2),['Ask again','Back to prompts']);await controls.get('Ask again').run();assert.deepEqual(calls,[['ai-ask-again',id]]);}
  }
});

test('only verified AI picks enter the game browser; unmatched names are read-only and expand when nothing is playable', async () => {
  for (const matched of [[],[{id:'game-1',name:'Installed',system:'A'}]]) {
    const page={children:[],append(...nodes){this.children.push(...nodes);}}, rows=[],viewControl={hidden:true};
    const ctx=vm.createContext({state:{epoch:1},$:id=>id==='web-view-control'?viewControl:page,
      header(){},breadcrumbs(){},button:label=>({label}),el:(tag,attrs,...children)=>({tag,attrs,children:children.flat()}),
      gameDetails(){},gameActions(){},renderBrowser:r=>{rows.push(...r);return {classList:{add(){}}};}});
    vm.runInContext(section('async function aiGuidesPage(', '\nasync function aiGuideAction('),ctx);
    await ctx.aiGuidesPage({results:true},1,{enabled:true,guide:{title:'Answer',intro:'Try these',games:matched,unmatched:[{system:'B',title:'Other edition'}]}});
    const detail=page.children.find(n=>n.tag==='details');
    assert.equal(detail.attrs.open,!matched.length);
    assert.equal(detail.children[0].children[0],'Unmatched recommendations (1)');
    const [name]=detail.children.find(n=>n.tag==='ul').children;
    assert.equal(name.tag,'li');assert.deepEqual(Array.from(name.children),['B · Other edition']);
    assert.deepEqual(rows.map(r=>r.id),matched.map(r=>r.id));
    assert.equal(viewControl.hidden,!matched.length);
  }
});

test('quick questions use the existing generation action once without naming or saving a prompt', async () => {
  const calls=[],buttons=new Map(); let dialog;
  const ctx=vm.createContext({state:{epoch:1},$:()=>({append(){}}),header(){},el:(tag,attrs)=>({tag,attrs,append(){}}),
    field:(label,control)=>({label,control}),button:(name,run)=>{buttons.set(name,run);return {};},
    formModal:(title,fields,send,label)=>{dialog={title,fields,send,label};},
    aiGuideAction:(_r,_e,action,args)=>calls.push([action,args])});
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function aiGuideAction('),ctx);
  await ctx.aiGuidesPage({},1,{enabled:true,prompts:[],builtins:[]});
  buttons.get('Ask quick question')();
  assert.equal(dialog.label,'Send');assert.equal(dialog.fields.length,1);
  const {control}=dialog.fields[0]; assert.equal(control.tag,'textarea'); assert.ok(control.attrs.required);
  assert.deepEqual(calls,[],'opening or dismissing the form must not generate anything');
  control.value='Find short Arcade games.';await dialog.send();
  assert.equal(calls.length,1);assert.equal(calls[0][0],'ai-generate');
  assert.deepEqual(Object.keys(calls[0][1]),['question']);assert.equal(calls[0][1].question,control.value);
});

test('custom prompt edits live in their own attached menu; Last Prompt reopens without a provider request', async () => {
  const buttons=[], page={children:[],append(...part){this.children.push(...part);}}, nav=[], dialogs=[], calls=[];
  const el=(tag,attrs,...children)=>({tag,attrs,children:children.flat(),append(...xs){this.children.push(...xs);},setAttribute(k,v){this.attrs[k]=v;}});
  const ctx=vm.createContext({state:{epoch:1},location:{hash:'#ai-guides'},$:()=>page,header(){},notice(){},field(){},select:()=>({value:'search'}),el,
    button:(label,run)=>{const node=el('button',{},label);node.label=label;node.run=run;buttons.push(node);return node;},
    modal:(title,...content)=>dialogs.push({title,content}),go:(...v)=>nav.push(v),command:async n=>calls.push(n)});
  vm.runInContext(section('async function aiGuidesPage(', '\nasync function checkCatalogue('),ctx);
  const model={enabled:true,guide:{title:'Picks'},builtins:[['Hidden gems','q1'],['Quick sessions','q2']],prompts:[['My request','custom question']]};
  await ctx.aiGuidesPage({},1,model);
  const primary=page.children.find(e=>e?.attrs?.class==='actions prompt-primary');
  assert.deepEqual(primary.children.map(x=>x.label),['I’m Feeling Lucky','Ask quick question','Last Prompt']);
  primary.children[2].run();assert.equal(nav[0][0],'ai-guides');assert.equal(nav[0][1].results,true);assert.equal(calls.length,0);
  assert.ok(!buttons.some(b=>['Edit prompt','Delete prompt'].includes(b.label)));
  const menu=buttons.find(b=>b.attrs['aria-label']==='Options for My request');
  assert.ok(menu);menu.run();assert.equal(dialogs[0].title,'My request');
  assert.deepEqual(dialogs[0].content[0].children.map(c=>c.label),['Edit prompt','Delete prompt']);
});
