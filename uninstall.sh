#!/bin/sh
# Usage: ./uninstall.sh [--dry-run] ["/path/to/another copy.app" ...]
set -eu
if [ "$(uname -s)" != Darwin ]; then
    echo 'This uninstaller requires macOS.' >&2
    exit 1
fi
# Both uninstallers edit the same per-user Launch Services preferences.
lock="$(getconf DARWIN_USER_TEMP_DIR)nabi-launchservices-uninstall.lock"
exec /usr/bin/lockf -k "$lock" /usr/bin/osascript -l JavaScript - "$@" <<'JXA'
ObjC.import('AppKit')

const ids = ["saro.nabi.NabiView","dev.nabi.NabiView","saro.nabi.view","dev.nabi.view"]
const known = new Set(ids.map(id => id.toLowerCase()))
const fm = $.NSFileManager.defaultManager
const workspace = $.NSWorkspace.sharedWorkspace
const home = ObjC.unwrap($.NSHomeDirectory())
const applications = ['/Applications', home + '/Applications']
const domain = 'com.apple.LaunchServices/com.apple.launchservices.secure'

function appId(path) {
    for (const suffix of ['/Contents/Info.plist', '/Info.plist']) {
        const info = $.NSDictionary.dictionaryWithContentsOfFile(path + suffix)
        if (!info.isNil()) return (ObjC.unwrap(info.objectForKey('CFBundleIdentifier')) || '').toLowerCase()
    }
    return ''
}

function registeredPaths() {
    const paths = new Set()
    for (const id of ids) {
        const urls = workspace.URLsForApplicationsWithBundleIdentifier(id)
        for (let i = 0; i < urls.count; i++) {
            const path = ObjC.unwrap(urls.objectAtIndex(i).path)
            if (known.has(appId(path))) paths.add(path)
        }
    }
    return paths
}

function updateDefaults(preview) {
    const prefs = $.NSUserDefaults.alloc.initWithSuiteName(domain)
    const entries = prefs.objectForKey('LSHandlers')
    if (entries.isNil()) return
    const kept = $.NSMutableArray.alloc.init
    const roles = ['LSHandlerRoleAll', 'LSHandlerRoleViewer', 'LSHandlerRoleEditor',
                   'LSHandlerRoleShell', 'LSHandlerRoleNone']
    let changed = 0
    for (let i = 0; i < entries.count; i++) {
        const original = entries.objectAtIndex(i)
        const matched = roles.filter(k => known.has(String(ObjC.unwrap(original.objectForKey(k))).toLowerCase()))
        if (!matched.length) {
            kept.addObject(original)
            continue
        }
        changed++
        const item = original.mutableCopy
        const originalVersions = item.objectForKey('LSHandlerPreferredVersions')
        const versions = originalVersions.isNil() ? null : originalVersions.mutableCopy
        for (const k of matched) {
            item.removeObjectForKey(k)
            if (versions) versions.removeObjectForKey(k)
        }
        if (versions) item.setObjectForKey(versions, 'LSHandlerPreferredVersions')
        if (roles.some(k => !item.objectForKey(k).isNil())) kept.addObject(item)
    }
    if (changed) {
        console.log('Clear default app entries: ' + changed)
        if (!preview) {
            prefs.setObjectForKey(kept, 'LSHandlers')
            if (!prefs.synchronize) throw Error('Could not save default app changes')
        }
    }
}

function unregister(paths, preview) {
    for (const path of paths) {
        console.log('Unregister: ' + path)
        if (preview) continue
        const task = $.NSTask.alloc.init
        task.launchPath = '/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister'
        task.arguments = ['-u', path]
        task.launch
        task.waitUntilExit
        if (task.terminationStatus !== 0) throw Error('Could not unregister: ' + path)
    }
}

function run(args) {
    const preview = args[0] === '--dry-run'
    if (preview) args.shift()
    if (args.some(a => a.startsWith('-'))) throw Error('Usage: ./uninstall.sh [--dry-run] [path.app ...]')
    const registered = registeredPaths()
    const installs = new Set()
    for (const dir of applications) {
        if (!fm.fileExistsAtPath(dir)) continue
        const entries = fm.enumeratorAtURLIncludingPropertiesForKeysOptionsErrorHandler(
            $.NSURL.fileURLWithPath(dir), $([]), 6, $()) // Skip hidden files and package contents.
        let url
        while (!(url = entries.nextObject).isNil()) {
            const path = ObjC.unwrap(url.path)
            if (path.toLowerCase().endsWith('.app') && known.has(appId(path))) installs.add(path)
        }
    }
    for (const path of registered) {
        const parent = ObjC.unwrap($(path).stringByDeletingLastPathComponent)
        if ([home + '/Downloads', home + '/Desktop'].includes(parent)) installs.add(path)
    }
    for (const arg of args) {
        const path = ObjC.unwrap($.NSURL.fileURLWithPath(arg).standardizedURL.path)
        if (!path.toLowerCase().endsWith('.app') || !known.has(appId(path))) {
            throw Error('Unexpected app bundle: ' + path)
        }
        installs.add(path)
    }
    if (!preview) {
        for (const id of ids) {
            const apps = $.NSRunningApplication.runningApplicationsWithBundleIdentifier(id)
            for (let i = 0; i < apps.count; i++) {
                const app = apps.objectAtIndex(i)
                app.terminate
                for (let n = 0; n < 50 && !app.terminated; n++) $.NSThread.sleepForTimeInterval(0.1)
                if (!app.terminated) throw Error('Quit the app and retry: ' + id)
            }
        }
    }
    unregister(registered, preview)
    for (const path of installs) {
        console.log('Move to Trash: ' + path)
        if (preview) continue
        if (!known.has(appId(path))) throw Error('Bundle changed: ' + path)
        const error = Ref()
        if (!fm.trashItemAtURLResultingItemURLError($.NSURL.fileURLWithPath(path), Ref(), error)) {
            throw Error(path + ': ' + ObjC.unwrap(error[0].localizedDescription))
        }
    }
    updateDefaults(preview)
    if (!preview) {
        let remaining = Array.from(registeredPaths())
        // A path can have multiple Launch Services records.
        for (let retry = 0; remaining.length && retry < 3; retry++) {
            unregister(remaining, false)
            remaining = Array.from(registeredPaths())
        }
        if (remaining.length) throw Error('Still registered: ' + remaining.join(', '))
    }
    console.log(preview ? 'Preview complete.' : 'NABI View uninstall complete.')
}
JXA
