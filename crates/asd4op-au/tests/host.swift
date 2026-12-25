// A small Mac host for the installed asd.4op: plays it, saves and loads its state, and uses its
// window as a person does, with pictures of it for a look. `.github/workflows/release.yml` runs it.
// It clicks on an accent colour, so it changes the settings of whoever runs it.
//
// Usage: host <folder for the pictures>

import AVFoundation
import AppKit
import AudioToolbox
import CoreAudioKit

let volume: AudioUnitParameterID = 0

/// Places on asd.4op's screen, 960 x 560 at 100 %.
/// `asd4op-ui/tests/controls/mac_host.rs` checks them on every system.
let mainPage = NSPoint(x: 202, y: 522)
let volumeKnob = NSPoint(x: 555, y: 494)
let logo = NSPoint(x: 39, y: 29)
let amber = NSPoint(x: 82, y: 24)

var failures = 0

func check(_ holds: Bool, _ what: String) {
    print(holds ? "ok      " : "FAILED  ", what)
    if !holds { failures += 1 }
}

func give(up what: String) -> Never {
    print("FAILED  ", what)
    exit(1)
}

func must(_ status: OSStatus, _ what: String) {
    if status != noErr { give(up: "\(what): error \(status)") }
}

func code(_ text: String) -> OSType {
    text.utf8.reduce(0) { $0 << 8 | OSType($1) }
}

/// Lets timers run and windows draw, as in a host between two events.
func wait(_ seconds: Double) {
    let end = Date(timeIntervalSinceNow: seconds)
    while Date() < end {
        let next = min(end, Date(timeIntervalSinceNow: 0.01))
        while let event = NSApp.nextEvent(matching: .any, until: next, inMode: .default, dequeue: true) {
            NSApp.sendEvent(event)
        }
    }
}

final class Synth {
    let unit: AudioUnit
    private var played: Float64 = 0
    private let buffer: AVAudioPCMBuffer

    init() {
        var wanted = AudioComponentDescription(
            componentType: code("aumu"), componentSubType: code("A4op"),
            componentManufacturer: code("Asd3"), componentFlags: 0, componentFlagsMask: 0)
        guard let component = AudioComponentFindNext(nil, &wanted) else {
            give(up: "macOS does not know asd.4op")
        }
        var made: AudioUnit?
        must(AudioComponentInstanceNew(component, &made), "making an asd.4op")
        unit = made!
        let format = AVAudioFormat(standardFormatWithSampleRate: 48_000, channels: 2)!
        var stream = format.streamDescription.pointee
        let size = UInt32(MemoryLayout<AudioStreamBasicDescription>.size)
        must(
            AudioUnitSetProperty(
                unit, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Output, 0, &stream, size),
            "setting the format")
        buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 512)!
        buffer.frameLength = 512
        must(AudioUnitInitialize(unit), "starting")
    }

    func close() {
        AudioUnitUninitialize(unit)
        AudioComponentInstanceDispose(unit)
    }

    func midi(_ status: UInt32, _ first: UInt32, _ second: UInt32) {
        must(MusicDeviceMIDIEvent(unit, status, first, second, 0), "a MIDI message")
    }

    /// Plays on and returns the loudest sample.
    func play(blocks: Int) -> Float {
        var loudest: Float = 0
        for _ in 0..<blocks {
            var flags = AudioUnitRenderActionFlags()
            var time = AudioTimeStamp()
            time.mFlags = .sampleTimeValid
            time.mSampleTime = played
            must(
                AudioUnitRender(unit, &flags, &time, 0, 512, buffer.mutableAudioBufferList),
                "playing")
            played += 512
            for side in 0..<2 {
                for sample in 0..<512 {
                    loudest = max(loudest, abs(buffer.floatChannelData![side][sample]))
                }
            }
        }
        return loudest
    }

    var parameters: [AudioUnitParameterID] {
        var size: UInt32 = 0
        must(
            AudioUnitGetPropertyInfo(
                unit, kAudioUnitProperty_ParameterList, kAudioUnitScope_Global, 0, &size, nil),
            "counting the parameters")
        var ids = [AudioUnitParameterID](
            repeating: 0, count: Int(size) / MemoryLayout<AudioUnitParameterID>.size)
        must(
            AudioUnitGetProperty(
                unit, kAudioUnitProperty_ParameterList, kAudioUnitScope_Global, 0, &ids, &size),
            "listing the parameters")
        return ids
    }

    subscript(id: AudioUnitParameterID) -> Float {
        get {
            var value: AudioUnitParameterValue = 0
            must(
                AudioUnitGetParameter(unit, id, kAudioUnitScope_Global, 0, &value),
                "reading a parameter")
            return value
        }
        set {
            must(
                AudioUnitSetParameter(unit, id, kAudioUnitScope_Global, 0, newValue, 0),
                "setting a parameter")
        }
    }

    /// A value the parameter does not start with.
    func otherValue(of id: AudioUnitParameterID) -> Float {
        var info = AudioUnitParameterInfo()
        var size = UInt32(MemoryLayout<AudioUnitParameterInfo>.size)
        must(
            AudioUnitGetProperty(
                unit, kAudioUnitProperty_ParameterInfo, kAudioUnitScope_Global, id, &info, &size),
            "asking about a parameter")
        info.cfNameString?.release()
        return info.defaultValue == info.maxValue ? info.minValue : info.maxValue
    }

    /// What a host writes into a song.
    var state: NSDictionary {
        get {
            var saved: Unmanaged<CFDictionary>?
            var size = UInt32(MemoryLayout<Unmanaged<CFDictionary>?>.size)
            must(
                AudioUnitGetProperty(
                    unit, kAudioUnitProperty_ClassInfo, kAudioUnitScope_Global, 0, &saved, &size),
                "saving")
            return saved!.takeRetainedValue() as NSDictionary
        }
        set {
            var saved = Unmanaged.passUnretained(newValue as CFDictionary)
            let size = UInt32(MemoryLayout<Unmanaged<CFDictionary>>.size)
            must(
                AudioUnitSetProperty(
                    unit, kAudioUnitProperty_ClassInfo, kAudioUnitScope_Global, 0, &saved, size),
                "loading")
        }
    }

    /// asd.4op's own bytes in the state.
    var sound: Data { state["data"] as! Data }

    /// The view that hosts put into their window.
    func view() -> NSView {
        let info = UnsafeMutablePointer<AudioUnitCocoaViewInfo>.allocate(capacity: 1)
        defer { info.deallocate() }
        var size = UInt32(MemoryLayout<AudioUnitCocoaViewInfo>.size)
        must(
            AudioUnitGetProperty(
                unit, kAudioUnitProperty_CocoaUI, kAudioUnitScope_Global, 0, info, &size),
            "asking for the window")
        let place = info.pointee.mCocoaAUViewBundleLocation.takeRetainedValue() as URL
        let name = info.pointee.mCocoaAUViewClass.takeUnretainedValue() as String
        guard let maker = Bundle(url: place)?.classNamed(name) as? NSObject.Type,
            let factory = maker.init() as? AUCocoaUIBase,
            let view = factory.uiView(forAudioUnit: unit, with: NSSize(width: 400, height: 300)) as NSView?
        else { give(up: "no view of class \(name)") }
        return view
    }
}

/// A window with an asd.4op in it, and the user's mouse.
final class Editor {
    let window: NSWindow
    let view: NSView
    let screen: NSView

    init(_ synth: Synth) {
        view = synth.view()
        window = NSWindow(
            contentRect: NSRect(origin: NSPoint(x: 100, y: 100), size: view.frame.size),
            styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView!.addSubview(view)
        guard let inner = view.subviews.first else { give(up: "asd.4op has put nothing into the view") }
        screen = inner
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        wait(1)
    }

    func close() {
        view.removeFromSuperview()
        window.close()
        wait(0.2)
    }

    private func send(_ type: NSEvent.EventType, _ at: NSPoint) {
        // asd.4op's places are for 960 x 560.
        let scale = screen.bounds.width / 960
        let place = screen.convert(NSPoint(x: at.x * scale, y: at.y * scale), to: nil)
        let event = NSEvent.mouseEvent(
            with: type, location: place, modifierFlags: [],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
            context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
        if type == .mouseMoved {
            // Windows only pass this on while the real pointer is over them.
            screen.mouseMoved(with: event)
        } else {
            window.sendEvent(event)
        }
        wait(0.05)
    }

    func drag(from: NSPoint, up: CGFloat) {
        send(.mouseMoved, from)
        send(.leftMouseDown, from)
        for step in stride(from: 0, through: up, by: 5) {
            send(.leftMouseDragged, NSPoint(x: from.x, y: from.y - step))
        }
        send(.leftMouseUp, NSPoint(x: from.x, y: from.y - up))
        wait(0.2)
    }

    func click(_ at: NSPoint) {
        send(.mouseMoved, at)
        send(.leftMouseDown, at)
        send(.leftMouseUp, at)
        wait(0.2)
    }

    /// The window as it is on the display, in a file too.
    func picture(_ name: String) -> NSBitmapImageRep {
        let file = pictures.appendingPathComponent("\(name).png")
        let camera = Process()
        camera.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
        camera.arguments = ["-x", "-o", "-l", "\(window.windowNumber)", file.path]
        try! camera.run()
        camera.waitUntilExit()
        guard let data = try? Data(contentsOf: file), let picture = NSBitmapImageRep(data: data)
        else { give(up: "macOS allows no picture of the window") }
        return picture
    }
}

func colours(_ picture: NSBitmapImageRep) -> Set<UInt32> {
    var found = Set<UInt32>()
    for y in stride(from: 0, to: picture.pixelsHigh, by: 2) {
        for x in stride(from: 0, to: picture.pixelsWide, by: 2) {
            var pixel = [Int](repeating: 0, count: 4)
            picture.getPixel(&pixel, atX: x, y: y)
            found.insert(UInt32(pixel[0]) << 16 | UInt32(pixel[1]) << 8 | UInt32(pixel[2]))
        }
    }
    return found
}

setvbuf(stdout, nil, _IONBF, 0)
guard CommandLine.arguments.count == 2 else { give(up: "usage: host <folder for the pictures>") }
let pictures = URL(fileURLWithPath: CommandLine.arguments[1])
NSApplication.shared.setActivationPolicy(.regular)
NSApp.finishLaunching()

// Sound.
let synth = Synth()
check(synth.play(blocks: 20) == 0, "silent before the first note")
synth.midi(0x90, 60, 100)
let loudest = synth.play(blocks: 50)
check(loudest > 0.01 && loudest <= 1, "a note sounds, up to \(loudest)")
synth.midi(0x80, 60, 0)
_ = synth.play(blocks: 400)
check(synth.play(blocks: 20) < 0.0001, "and ends after the key is let go")

// A song that is saved and opened again.
let untouched = synth.sound
let ids = synth.parameters
for id in ids { synth[id] = synth.otherValue(of: id) }
_ = synth.play(blocks: 4)
wait(0.2)
let song = synth.state
check(synth.sound != untouched, "\(ids.count) parameters are changed and saved")
let reopened = Synth()
reopened.state = song
check(reopened.sound == synth.sound, "a second asd.4op has the same sound after loading")
_ = reopened.play(blocks: 4)
wait(0.2)
check(reopened.sound == synth.sound, "and still has after playing")
let differing = ids.filter { reopened[$0] != synth[$0] }
check(differing.isEmpty, "the host reads the same values, except for \(differing)")
reopened.close()
synth.close()

// The window.
let seen = Synth()
var editor = Editor(seen)
check(editor.view.frame.size == NSSize(width: 960, height: 560), "the window is \(editor.view.frame.size)")
check(editor.screen.frame == editor.view.bounds, "asd.4op fills it: \(editor.screen.frame)")
print("note     the display's scale is \(editor.window.backingScaleFactor)")
let first = colours(editor.picture("opened"))
check(first.count > 100, "it shows \(first.count) colours")

editor.click(mainPage)
_ = editor.picture("main-page")
let before = seen[volume]
let saved = seen.sound
editor.drag(from: volumeKnob, up: 40)
check(seen.sound != saved, "a drag on the volume changes what is saved")
_ = seen.play(blocks: 4)
wait(0.2)
check(seen[volume] > before, "the host hears of it: \(before) to \(seen[volume])")
_ = editor.picture("volume-turned")

editor.view.frame = NSRect(x: 0, y: 0, width: 720, height: 420)
wait(0.3)
check(editor.screen.frame.size == NSSize(width: 720, height: 420), "it gets smaller with the host's window")
_ = editor.picture("smaller")

editor.click(logo)
editor.click(amber)
_ = editor.picture("amber")
editor.close()
let settings = NSHomeDirectory() + "/Library/Application Support/asd.4op/settings.conf"
let kept = (try? String(contentsOfFile: settings, encoding: .utf8)) ?? "nothing"
check(kept.contains("accent = amber") && kept.contains("width = 720"), "\(settings) keeps the colour and size: \(kept)")

editor = Editor(seen)
check(editor.view.frame.size == NSSize(width: 720, height: 420), "it opens again as it was: \(editor.view.frame.size)")
check(colours(editor.picture("opened-again")).count > 100, "and shows asd.4op")
editor.close()
seen.close()

// The other two, as far as finding their entries. They have checks of their own on Linux.
for (plugin, entry) in [("VST3/asd.4op.vst3", "GetPluginFactory"), ("VST3/asd.4op.vst3", "bundleEntry"), ("CLAP/asd.4op.clap", "clap_entry")] {
    let url = URL(fileURLWithPath: NSHomeDirectory() + "/Library/Audio/Plug-Ins/" + plugin)
    let bundle = CFBundleCreate(nil, url as CFURL)
    let found = bundle.flatMap { CFBundleGetDataPointerForName($0, entry as CFString) }
    check(found != nil, "\(plugin) loads and has \(entry)")
}

print(failures == 0 ? "All passed." : "\(failures) failed.")
exit(failures == 0 ? 0 : 1)
