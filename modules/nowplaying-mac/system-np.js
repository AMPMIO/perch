// Whatever macOS says is playing (a browser tab, Podcasts, any app that tells the system), read
// and controlled through MediaRemote, which osascript may use. Run by the Now Playing module:
//
//   osascript -l JavaScript system-np.js watch        a JSON line whenever it changes
//   osascript -l JavaScript system-np.js cmd <n>      0 play, 1 pause, 2 play/pause, 4 next, 5 previous
//   osascript -l JavaScript system-np.js seek <secs>
//
// Nothing leaves the Mac: this asks the system, not the app's servers.
ObjC.import('Foundation');
ObjC.import('AppKit');

function nonNil(v) {
  return v && !(v.isNil && v.isNil());
}

function emit(o) {
  const s = $(JSON.stringify(o) + '\n');
  $.NSFileHandle.fileHandleWithStandardOutput.writeData(s.dataUsingEncoding($.NSUTF8StringEncoding));
}

function load() {
  const MR = $.NSBundle.bundleWithPath('/System/Library/PrivateFrameworks/MediaRemote.framework/');
  MR.load;
  return $.NSClassFromString('MRNowPlayingRequest');
}

const K = 'kMRMediaRemoteNowPlayingInfo';

function snapshot(Req) {
  const o = { playing: !!Req.localIsPlaying };
  const item = Req.localNowPlayingItem;
  if (!nonNil(item)) return o;
  const info = item.nowPlayingInfo;
  const get = (k) => {
    if (!nonNil(info)) return null;
    const v = info.objectForKey(K + k);
    return nonNil(v) ? ObjC.unwrap(v) : null;
  };
  o.title = get('Title') || '';
  o.artist = get('Artist') || '';
  o.album = get('Album') || '';
  o.dur = get('Duration') || 0;
  let el = get('ElapsedTime') || 0;
  const rate = get('PlaybackRate');
  const ts = nonNil(info) ? info.objectForKey(K + 'Timestamp') : null;
  if (o.playing && nonNil(ts)) el += -ts.timeIntervalSinceNow * (rate == null ? 1 : rate);
  o.pos = o.dur > 0 ? Math.min(el, o.dur) : el;
  o.id = get('ContentItemIdentifier') || o.title + '|' + o.artist;
  const path = Req.localNowPlayingPlayerPath;
  const c = nonNil(path) ? path.client : null;
  if (nonNil(c)) {
    o.app = ObjC.unwrap(c.displayName) || '';
    o.bundle = ObjC.unwrap(c.bundleIdentifier) || '';
    o.parent = ObjC.unwrap(c.parentApplicationBundleIdentifier) || '';
  }
  return o;
}

// the app's icon, as a picture to show when the media has none
function icon(bundle, file) {
  const ws = $.NSWorkspace.sharedWorkspace;
  const url = ws.URLForApplicationWithBundleIdentifier(bundle);
  if (!nonNil(url)) return '';
  const img = ws.iconForFile(url.path);
  img.size = $.NSMakeSize(512, 512);
  const rep = $.NSBitmapImageRep.imageRepWithData(img.TIFFRepresentation);
  const png = rep.representationUsingTypeProperties(4, $());
  return png.writeToFileAtomically(file, true) ? file : '';
}

// the media's own picture, when the system has it
function artwork(Req, file) {
  try {
    const item = Req.localNowPlayingItem;
    const a = nonNil(item) && item.respondsToSelector('artwork') ? item.artwork : null;
    if (nonNil(a) && a.respondsToSelector('imageData')) {
      const d = a.imageData;
      if (nonNil(d) && d.length > 0 && d.writeToFileAtomically(file, true)) return file;
    }
  } catch (e) {}
  return '';
}

function run(argv) {
  const Req = load();
  if (argv[0] === 'cmd') {
    ObjC.bindFunction('MRMediaRemoteSendCommand', ['bool', ['int', 'id']]);
    return String($.MRMediaRemoteSendCommand(parseInt(argv[1]), $()));
  }
  if (argv[0] === 'seek') {
    ObjC.bindFunction('MRMediaRemoteSetElapsedTime', ['void', ['double']]);
    $.MRMediaRemoteSetElapsedTime(parseFloat(argv[1]));
    return 'ok';
  }
  const tmp = ObjC.unwrap($.NSTemporaryDirectory());
  let last = '', lastAt = 0, lastApp = '', iconFile = '', artFor = '', artFile = '';
  for (;;) {
    const o = snapshot(Req);
    const app = o.parent || o.bundle || '';
    if (app && app !== lastApp) {
      lastApp = app;
      iconFile = icon(app, tmp + 'perch-np-icon.png');
    }
    if (o.id && o.id !== artFor) {
      artFor = o.id;
      artFile = artwork(Req, tmp + 'perch-np-art.img');
    }
    o.icon = iconFile;
    o.art = artFile;
    const key = JSON.stringify([o.app, o.title, o.artist, o.playing, o.dur, o.art]);
    const now = Date.now() / 1000;
    if (key !== last || now - lastAt > 5) {
      emit(o);
      last = key;
      lastAt = now;
    }
    delay(1);
  }
}
