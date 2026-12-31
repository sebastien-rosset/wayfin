import Toybox.Lang;

// Minutes and seconds, as "3:07".
function formatElapsed(seconds as Number) as String {
    return (seconds / 60).format("%d") + ":" + (seconds % 60).format("%02d");
}

// What the screen says. A time is shown as running only while samples are being taken.
function statusText(hasRecording as Boolean, isRecording as Boolean, failed as Boolean,
        seconds as Number) as String {
    if (isRecording) {
        return "REC " + formatElapsed(seconds);
    }
    if (hasRecording) {
        return failed ? "Not saved" : "STOPPED";
    }
    return failed ? "Recording failed" : "START to record";
}

// Whether the boat is connected, and how many records it has not confirmed.
function linkText(state as String, waiting as Number) as String {
    return state + ", " + waiting.format("%d") + " waiting";
}
