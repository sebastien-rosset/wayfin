import Toybox.Lang;
import Toybox.Math;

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

// The link to the boat, and how many records it has not confirmed (SPEC-0232).
function linkText(state as String, waiting as Number) as String {
    return state + ", " + waiting.format("%d") + " waiting";
}

// The units the wearer chose for depth and distance.
class Units {
    var feet as Boolean;
    var kilometres as Boolean;

    function initialize(feetChosen as Boolean, kilometresChosen as Boolean) {
        feet = feetChosen;
        kilometres = kilometresChosen;
    }
}

function labelOf(number as Number) as String {
    switch (number) {
        case AWA: return "AWA";
        case AWS: return "AWS";
        case TWA: return "TWA";
        case TWS: return "TWS";
        case TWD: return "TWD";
        case SOG: return "SOG";
        case COG: return "COG";
        case HDG: return "HDG";
        case STW: return "STW";
        case DEPTH: return "DEPTH";
        case DEPTH_KEEL: return "UNDER KEEL";
        case DEPTH_SURFACE: return "DEPTH SURF";
        case DISTANCE: return "DIST";
        case BEARING: return "BRG";
        case CROSS_TRACK: return "XTE";
        case TIME_TO_GO: return "TTG";
        case END_DISTANCE: return "TO END";
        case END_TIME: return "TIME TO END";
    }
    return "";
}

// The unit after the label; empty for angles and times.
function unitOf(number as Number, units as Units) as String {
    switch (number) {
        case AWS:
        case TWS:
        case SOG:
        case STW:
            return "kn";
        case DEPTH:
        case DEPTH_KEEL:
        case DEPTH_SURFACE:
            return units.feet ? "ft" : "m";
        case DISTANCE:
        case CROSS_TRACK:
        case END_DISTANCE:
            return units.kilometres ? "km" : "nm";
    }
    return "";
}

// A value in the unit it is shown in; angles in degrees.
function inUnit(number as Number, value as Float, units as Units) as Float {
    switch (number) {
        case AWA:
        case TWA:
        case TWD:
        case COG:
        case HDG:
        case BEARING:
            return value * 180.0 / Math.PI;
        case AWS:
        case TWS:
        case SOG:
        case STW:
            return value * 3600.0 / 1852.0;
        case DEPTH:
        case DEPTH_KEEL:
        case DEPTH_SURFACE:
            return units.feet ? value / 0.3048 : value;
        case DISTANCE:
        case CROSS_TRACK:
        case END_DISTANCE:
            return value / (units.kilometres ? 1000.0 : 1852.0);
    }
    return value;
}

function valueText(number as Number, value as Float?, units as Units) as String {
    if (value == null) {
        return "--";
    }
    var shown = inUnit(number, value, units);
    var size = shown < 0 ? -shown : shown;
    switch (number) {
        case AWA:
        case TWA:
            var off = (size + 0.5).toNumber();
            return off.format("%d") + "°" + (off == 0 || off == 180 ? "" : (shown < 0 ? " P" : " S"));
        case TWD:
        case COG:
        case HDG:
        case BEARING:
            return (((shown + 360.5).toNumber()) % 360).format("%03d") + "°";
        case DISTANCE:
        case END_DISTANCE:
            return shown.format(shown < 10 ? "%.2f" : "%.1f");
        case CROSS_TRACK:
            var side = size < 0.005 ? "" : (shown < 0 ? " L" : " R");
            return size.format("%.2f") + side;
        case TIME_TO_GO:
        case END_TIME:
            var seconds = shown.toNumber();
            return seconds < 3600 ? formatElapsed(seconds)
                : (seconds / 3600).format("%d") + "h" + ((seconds / 60) % 60).format("%02d");
    }
    return shown.format("%.1f");
}

// The time of day so many seconds after `now`, which is in seconds after midnight.
function arrivalText(now as Number, toGo as Float?) as String {
    if (toGo == null) {
        return "--";
    }
    var at = (now + toGo.toNumber()) % 86400;
    return (at / 3600).format("%d") + ":" + ((at / 60) % 60).format("%02d");
}
