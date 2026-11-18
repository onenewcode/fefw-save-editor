// Native macOS probe used by tools/verify_ui.py.
//
// One small helper keeps every CoreGraphics/AppKit call in a checked, testable place instead
// of duplicating ctypes bindings in Python. Commands print one JSON object per line and exit
// nonzero with a message on stderr when the request cannot be performed.
//
//   windows  --pid <pid> [--title <title>]   on-screen, layer-0 windows owned by the pid
//   frontmost                                frontmost application pid
//   activate --pid <pid>                     bring the application to the front
//   resize   --pid <pid> --width <w> --height <h>
//   pointer                                  current pointer position
//   move     --x <x> --y <y>
//   click    --x <x> --y <y>
//   scroll   --lines <n>
//   key      --combo "cmd+shift+g"           named keys and modifier combos
//   type     --text <text>                   unicode text entry
//   trusted                                  accessibility trust for event posting

import AppKit
import ApplicationServices
import CoreGraphics
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func emit(_ value: [String: Any]) {
    guard let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) else {
        fail("cannot serialize probe result")
    }
    FileHandle.standardOutput.write(data)
    FileHandle.standardOutput.write(Data("\n".utf8))
}

func argument(_ name: String) -> String? {
    let args = CommandLine.arguments
    guard let index = args.firstIndex(of: name), index + 1 < args.count else {
        return nil
    }
    return args[index + 1]
}

func requiredArgument(_ name: String) -> String {
    guard let value = argument(name) else {
        fail("missing argument \(name)")
    }
    return value
}

func number(_ name: String) -> Double {
    guard let value = Double(requiredArgument(name)) else {
        fail("argument \(name) is not a number")
    }
    return value
}

func windowList(pid: pid_t, title: String) -> [[String: Any]] {
    let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
    guard let infos = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] else {
        return []
    }
    var windows: [[String: Any]] = []
    for info in infos {
        guard let owner = info[kCGWindowOwnerPID as String] as? pid_t, owner == pid else {
            continue
        }
        let layer = (info[kCGWindowLayer as String] as? NSNumber)?.intValue ?? 0
        guard layer == 0 else { continue }
        let name = info[kCGWindowName as String] as? String ?? ""
        if !title.isEmpty && !name.localizedCaseInsensitiveContains(title) {
            continue
        }
        let number = (info[kCGWindowNumber as String] as? NSNumber)?.intValue ?? 0
        let bounds = info[kCGWindowBounds as String] as? [String: Any] ?? [:]
        let x = (bounds["X"] as? NSNumber)?.doubleValue ?? 0
        let y = (bounds["Y"] as? NSNumber)?.doubleValue ?? 0
        let width = (bounds["Width"] as? NSNumber)?.doubleValue ?? 0
        let height = (bounds["Height"] as? NSNumber)?.doubleValue ?? 0
        windows.append([
            "id": String(number),
            "pid": Int(pid),
            "title": name,
            "x": x,
            "y": y,
            "width": width,
            "height": height,
        ])
    }
    return windows
}

func frontmostPid() -> pid_t? {
    return NSWorkspace.shared.frontmostApplication?.processIdentifier
}

func activate(pid: pid_t) -> Bool {
    guard let application = NSRunningApplication(processIdentifier: pid) else {
        return false
    }
    if #available(macOS 14.0, *) {
        _ = application.activate()
    } else {
        _ = application.activate(options: [.activateIgnoringOtherApps])
    }
    if frontmostPid() == pid {
        return true
    }
    // Some launches refuse the cooperative activation request; raise the window through the
    // accessibility API instead and confirm the application owns the frontmost slot.
    let axApplication = AXUIElementCreateApplication(pid)
    AXUIElementSetAttributeValue(
        axApplication,
        kAXFrontmostAttribute as CFString,
        kCFBooleanTrue
    )
    var windowsValue: CFTypeRef?
    if AXUIElementCopyAttributeValue(
        axApplication,
        kAXWindowsAttribute as CFString,
        &windowsValue
    ) == .success,
        let windows = windowsValue as? [AXUIElement],
        let window = windows.first
    {
        AXUIElementPerformAction(window, kAXRaiseAction as CFString)
    }
    usleep(250_000)
    return frontmostPid() == pid
}

func resize(pid: pid_t, width: Double, height: Double) -> Bool {
    let application = AXUIElementCreateApplication(pid)
    var windowsValue: CFTypeRef?
    guard AXUIElementCopyAttributeValue(
        application,
        kAXWindowsAttribute as CFString,
        &windowsValue
    ) == .success,
        let windows = windowsValue as? [AXUIElement],
        let window = windows.first
    else {
        return false
    }
    var size = CGSize(width: width, height: height)
    guard let value = AXValueCreate(.cgSize, &size) else {
        return false
    }
    return AXUIElementSetAttributeValue(
        window,
        kAXSizeAttribute as CFString,
        value
    ) == .success
}

func postMouse(_ type: CGEventType, _ point: CGPoint) {
    let event = CGEvent(
        mouseEventSource: nil,
        mouseType: type,
        mouseCursorPosition: point,
        mouseButton: .left
    )
    event?.post(tap: .cghidEventTap)
}

let keyCodes: [String: CGKeyCode] = [
    "a": 0, "s": 1, "d": 2, "f": 3, "h": 4, "g": 5, "z": 6, "x": 7, "c": 8, "v": 9,
    "b": 11, "q": 12, "w": 13, "e": 14, "r": 15, "y": 16, "t": 17, "1": 18, "2": 19,
    "3": 20, "4": 21, "6": 22, "5": 23, "equal": 24, "9": 25, "7": 26, "minus": 27,
    "8": 28, "0": 29, "o": 31, "u": 32, "i": 34, "p": 35, "l": 37, "j": 38, "k": 40,
    "n": 45, "m": 46, "comma": 43, "period": 47, "slash": 44, "semicolon": 41,
    "quote": 39, "backslash": 42, "bracketleft": 33, "bracketright": 30,
    "return": 36, "tab": 48, "space": 49, "delete": 51, "escape": 53,
    "left": 123, "right": 124, "down": 125, "up": 126,
    "home": 115, "end": 119, "pageup": 116, "pagedown": 121, "forwarddelete": 117,
]

func keyEvent(_ combo: String) -> (CGKeyCode, CGEventFlags) {
    var flags: CGEventFlags = []
    var key = combo.lowercased()
    for (name, flag) in [
        ("cmd", CGEventFlags.maskCommand),
        ("command", CGEventFlags.maskCommand),
        ("shift", CGEventFlags.maskShift),
        ("alt", CGEventFlags.maskAlternate),
        ("option", CGEventFlags.maskAlternate),
        ("ctrl", CGEventFlags.maskControl),
        ("control", CGEventFlags.maskControl),
    ] where key.hasPrefix(name + "+") {
        flags.insert(flag)
        key.removeFirst(name.count + 1)
    }
    guard let code = keyCodes[key] else {
        fail("unknown key \(combo)")
    }
    return (code, flags)
}

func postKey(_ combo: String) {
    let (code, flags) = keyEvent(combo)
    let down = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: true)
    down?.flags = flags
    down?.post(tap: .cghidEventTap)
    let up = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: false)
    up?.flags = flags
    up?.post(tap: .cghidEventTap)
}

func postText(_ text: String) {
    var characters = Array(text.utf16)
    guard let down = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: true),
          let up = CGEvent(keyboardEventSource: nil, virtualKey: 0, keyDown: false)
    else {
        fail("cannot create keyboard events")
    }
    down.keyboardSetUnicodeString(
        stringLength: characters.count,
        unicodeString: &characters
    )
    down.post(tap: .cghidEventTap)
    up.post(tap: .cghidEventTap)
}

let command = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : ""

switch command {
case "windows":
    let pid = pid_t(requiredArgument("--pid")) ?? 0
    emit(["windows": windowList(pid: pid, title: argument("--title") ?? "")])
case "frontmost":
    emit(["pid": Int(frontmostPid() ?? 0)])
case "activate":
    let pid = pid_t(requiredArgument("--pid")) ?? 0
    emit(["activated": activate(pid: pid), "pid": Int(pid)])
case "resize":
    let pid = pid_t(requiredArgument("--pid")) ?? 0
    let ok = resize(pid: pid, width: number("--width"), height: number("--height"))
    emit(["resized": ok])
case "pointer":
    let point = CGEvent(source: nil)?.location ?? .zero
    emit(["x": Double(point.x), "y": Double(point.y)])
case "move":
    let point = CGPoint(x: number("--x"), y: number("--y"))
    postMouse(.mouseMoved, point)
    emit(["moved": true, "x": Double(point.x), "y": Double(point.y)])
case "click":
    let point = CGPoint(x: number("--x"), y: number("--y"))
    postMouse(.mouseMoved, point)
    usleep(60_000)
    postMouse(.leftMouseDown, point)
    usleep(80_000)
    postMouse(.leftMouseUp, point)
    emit(["clicked": true, "x": Double(point.x), "y": Double(point.y)])
case "scroll":
    let lines = Int32(number("--lines"))
    let event = CGEvent(
        scrollWheelEvent2Source: nil,
        units: .line,
        wheelCount: 1,
        wheel1: lines,
        wheel2: 0,
        wheel3: 0
    )
    event?.post(tap: .cghidEventTap)
    emit(["scrolled": lines])
case "key":
    postKey(requiredArgument("--combo"))
    emit(["key": requiredArgument("--combo")])
case "type":
    let text = requiredArgument("--text")
    postText(text)
    emit(["typed": text.count])
case "trusted":
    emit(["accessibility": AXIsProcessTrusted()])
default:
    fail("unknown command \(command)")
}
