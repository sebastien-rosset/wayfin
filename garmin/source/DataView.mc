import Toybox.Graphics;
import Toybox.Lang;
import Toybox.Math;
import Toybox.System;
import Toybox.Timer;
import Toybox.WatchUi;

const GREY = 0x9aa3ad;
const BLUE = 0x4cc3ff;
const ORANGE = 0xffaa00;

// Draws the page shown (SPEC-0235). The screen is black, night and day.
class DataView extends WatchUi.View {
    private var mRecorder as Recorder;
    private var mLink as Link;
    private var mData as BoatData;
    private var mTrends as Trends;
    private var mPages as Pages;
    private var mUnits as Units;
    private var mHelm as Helm;
    private var mTimer as Timer.Timer = new Timer.Timer();

    function initialize(recorder as Recorder, link as Link, data as BoatData, trends as Trends,
            pages as Pages, units as Units, helm as Helm) {
        View.initialize();
        mHelm = helm;
        mRecorder = recorder;
        mLink = link;
        mData = data;
        mTrends = trends;
        mPages = pages;
        mUnits = units;
    }

    function onShow() as Void {
        mTimer.start(method(:tick), 1000, true);
    }

    function onHide() as Void {
        mTimer.stop();
    }

    function tick() as Void {
        WatchUi.requestUpdate();
    }

    function onUpdate(dc as Graphics.Dc) as Void {
        dc.setColor(Graphics.COLOR_WHITE, Graphics.COLOR_BLACK);
        dc.clear();
        var page = mPages.current();
        if (page == null) {
            status(dc);
            // The status page tells of the link itself.
            text(dc, 500, 100, Graphics.FONT_XTINY, helmText(mHelm.state), Graphics.COLOR_WHITE);
            return;
        }
        var now = System.getTimer();
        switch (page["k"] as Number) {
            case KIND_WIND:
                wind(dc, now);
                break;
            case KIND_NUMBERS:
                numbers(dc, page["v"] as Array<Number>, now);
                break;
            case KIND_TREND:
                trend(dc, (page["v"] as Array<Number>)[0], page["m"] as Number, now);
                break;
            case KIND_NEXT:
                nextPoint(dc, now);
                break;
        }
        var link = mLink.state();
        var connected = link.equals("connected");
        var top = topLine(mHelm.state, link);
        // A trend keeps its points after the values are gone, so it stays marked.
        if (mData.replayed(now) || ((page["k"] as Number) == KIND_TREND && mTrends.replayed())) {
            replayMark(dc, top.length() == 0 ? "REPLAY" : "REPLAY, " + top);
        } else {
            text(dc, 500, 60, Graphics.FONT_XTINY, top,
                connected ? Graphics.COLOR_WHITE : Graphics.COLOR_YELLOW);
        }
        if (mRecorder.isRecording()) {
            dc.setColor(Graphics.COLOR_RED, Graphics.COLOR_TRANSPARENT);
            dc.fillCircle(dc.getWidth() / 2, dc.getHeight() - 14, 6);
        }
    }

    // Centred text; x and y are thousandths of the screen.
    private function text(dc as Graphics.Dc, x as Number, y as Number, font as Graphics.FontDefinition,
            what as String, colour as Number) as Void {
        dc.setColor(colour, Graphics.COLOR_TRANSPARENT);
        dc.drawText(dc.getWidth() * x / 1000, dc.getHeight() * y / 1000, font, what,
            Graphics.TEXT_JUSTIFY_CENTER | Graphics.TEXT_JUSTIFY_VCENTER);
    }

    // Black on orange across the top: what is shown is not the boat now.
    private function replayMark(dc as Graphics.Dc, what as String) as Void {
        var size = dc.getTextDimensions(what, Graphics.FONT_XTINY);
        var y = dc.getHeight() * 70 / 1000;
        dc.setColor(ORANGE, Graphics.COLOR_TRANSPARENT);
        dc.fillRectangle((dc.getWidth() - size[0]) / 2 - 8, y - size[1] / 2, size[0] + 16, size[1]);
        text(dc, 500, 70, Graphics.FONT_XTINY, what, Graphics.COLOR_BLACK);
    }

    private function status(dc as Graphics.Dc) as Void {
        var recording = statusText(mRecorder.hasRecording(), mRecorder.isRecording(),
            mRecorder.hasFailed(), mRecorder.seconds());
        text(dc, 500, 500, Graphics.FONT_MEDIUM, recording, Graphics.COLOR_WHITE);
        text(dc, 500, 250, Graphics.FONT_XTINY, linkText(mLink.state(), mLink.waiting()), GREY);
        text(dc, 500, 750, Graphics.FONT_XTINY, BUILD, GREY);
    }

    private function heading(number as Number) as String {
        var unit = unitOf(number, mUnits);
        return unit.length() == 0 ? labelOf(number) : labelOf(number) + " " + unit;
    }

    // A label and its value, large when the page has room.
    private function cell(dc as Graphics.Dc, x as Number, y as Number, number as Number,
            large as Boolean, now as Number) as Void {
        var value = valueText(number, mData.get(number, now), mUnits);
        text(dc, x, y - (large ? 140 : 90), Graphics.FONT_XTINY, heading(number), GREY);
        text(dc, x, y + 20, large ? Graphics.FONT_LARGE : Graphics.FONT_MEDIUM, value,
            Graphics.COLOR_WHITE);
    }

    private function numbers(dc as Graphics.Dc, values as Array<Number>, now as Number) as Void {
        var count = values.size();
        if (count == 1) {
            cell(dc, 500, 520, values[0], true, now);
        } else if (count == 2) {
            cell(dc, 500, 320, values[0], true, now);
            cell(dc, 500, 710, values[1], true, now);
        } else if (count == 3) {
            cell(dc, 500, 320, values[0], true, now);
            cell(dc, 290, 710, values[1], false, now);
            cell(dc, 710, 710, values[2], false, now);
        } else {
            cell(dc, 290, 350, values[0], false, now);
            cell(dc, 710, 350, values[1], false, now);
            cell(dc, 290, 700, values[2], false, now);
            cell(dc, 710, 700, values[3], false, now);
        }
    }

    // A point at an angle off the bow, starboard positive, at a radius.
    private function around(dc as Graphics.Dc, angle as Float, radius as Number) as Array<Number> {
        return [dc.getWidth() / 2 + (radius * Math.sin(angle)).toNumber(),
            dc.getHeight() / 2 - (radius * Math.cos(angle)).toNumber()] as Array<Number>;
    }

    // An arrow at the rim for where a wind comes from; none for a wind not heard.
    private function arrow(dc as Graphics.Dc, angle as Float?, colour as Number) as Void {
        if (angle == null) {
            return;
        }
        var radius = dc.getWidth() / 2;
        dc.setColor(colour, Graphics.COLOR_TRANSPARENT);
        dc.fillPolygon([around(dc, angle, radius * 4 / 5), around(dc, angle - 0.1, radius - 2),
            around(dc, angle + 0.1, radius - 2)] as Array<Graphics.Point2D>);
    }

    private function wind(dc as Graphics.Dc, now as Number) as Void {
        var centre = dc.getWidth() / 2;
        var rim = centre - 6;
        dc.setPenWidth(10);
        // Connect IQ counts degrees from 3 o'clock, anticlockwise; the bow is at 90.
        dc.setColor(Graphics.COLOR_RED, Graphics.COLOR_TRANSPARENT);
        dc.drawArc(centre, dc.getHeight() / 2, rim, Graphics.ARC_COUNTER_CLOCKWISE, 112, 150);
        dc.setColor(Graphics.COLOR_GREEN, Graphics.COLOR_TRANSPARENT);
        dc.drawArc(centre, dc.getHeight() / 2, rim, Graphics.ARC_COUNTER_CLOCKWISE, 30, 68);
        dc.setPenWidth(3);
        dc.setColor(Graphics.COLOR_DK_GRAY, Graphics.COLOR_TRANSPARENT);
        for (var i = 0; i < 12; i++) {
            var from = around(dc, i * Math.PI / 6, centre - 22);
            var to = around(dc, i * Math.PI / 6, centre - 8);
            dc.drawLine(from[0], from[1], to[0], to[1]);
        }
        dc.setPenWidth(1);
        arrow(dc, mData.get(TWA, now), BLUE);
        arrow(dc, mData.get(AWA, now), Graphics.COLOR_YELLOW);
        text(dc, 500, 270, Graphics.FONT_XTINY, "AWA", GREY);
        text(dc, 500, 390, Graphics.FONT_LARGE, valueText(AWA, mData.get(AWA, now), mUnits),
            Graphics.COLOR_WHITE);
        text(dc, 320, 540, Graphics.FONT_XTINY, "AWS", GREY);
        text(dc, 320, 650, Graphics.FONT_MEDIUM, valueText(AWS, mData.get(AWS, now), mUnits),
            Graphics.COLOR_YELLOW);
        text(dc, 680, 540, Graphics.FONT_XTINY, "TWS", GREY);
        text(dc, 680, 650, Graphics.FONT_MEDIUM, valueText(TWS, mData.get(TWS, now), mUnits), BLUE);
        text(dc, 500, 820, Graphics.FONT_XTINY,
            "TWA " + valueText(TWA, mData.get(TWA, now), mUnits), GREY);
    }

    private function trend(dc as Graphics.Dc, number as Number, minutes as Number,
            now as Number) as Void {
        text(dc, 500, 150, Graphics.FONT_XTINY,
            heading(number) + " · " + minutes.format("%d") + " min", GREY);
        text(dc, 500, 290, Graphics.FONT_LARGE, valueText(number, mData.get(number, now), mUnits),
            BLUE);
        var line = mTrends.line(number, minutes);
        var range = leastAndMost(line);
        if (range == null) {
            text(dc, 500, 560, Graphics.FONT_XTINY, "no trend yet", GREY);
            return;
        }
        var least = range[0];
        var most = range[1];
        var height = most - least < 0.1 ? 0.1 : most - least;
        var points = minutes * 60000 / TREND_EVERY;
        var left = dc.getWidth() * 12 / 100;
        var width = dc.getWidth() * 76 / 100;
        var bottom = dc.getHeight() * 74 / 100;
        var tall = dc.getHeight() * 32 / 100;
        dc.setColor(Graphics.COLOR_DK_GRAY, Graphics.COLOR_TRANSPARENT);
        for (var i = 0; i <= 2; i++) {
            dc.drawLine(left, bottom - tall * i / 2, left + width, bottom - tall * i / 2);
        }
        // The top and bottom lines are the most and the least of what is drawn.
        text(dc, 860, 390, Graphics.FONT_XTINY, valueText(number, most, mUnits), GREY);
        text(dc, 860, 770, Graphics.FONT_XTINY, valueText(number, least, mUnits), GREY);
        dc.setColor(BLUE, Graphics.COLOR_TRANSPARENT);
        dc.setPenWidth(4);
        var before = null as Array<Number>?;
        for (var i = 0; i < line.size(); i++) {
            var value = line[i] as Float?;
            if (value == null) {
                before = null;
                continue;
            }
            // The newest is at the right edge.
            var x = left + width * (points - line.size() + i) / (points - 1);
            var y = bottom - (tall * ((value - least) / height)).toNumber();
            if (before == null) {
                dc.fillCircle(x, y, 2);
            } else {
                dc.drawLine(before[0], before[1], x, y);
            }
            before = [x, y] as Array<Number>;
        }
        dc.setPenWidth(1);
        text(dc, 500, 850, Graphics.FONT_XTINY,
            "-" + minutes.format("%d") + " min to now", GREY);
    }

    private function nextPoint(dc as Graphics.Dc, now as Number) as Void {
        var distance = mData.get(DISTANCE, now);
        if (saysNoCourse(mData.get(COURSE, now))) {
            text(dc, 500, 500, Graphics.FONT_MEDIUM, "No course", GREY);
            return;
        }
        text(dc, 500, 160, Graphics.FONT_TINY, mData.name(now), GREY);
        text(dc, 500, 330, Graphics.FONT_LARGE, valueText(DISTANCE, distance, mUnits),
            Graphics.COLOR_WHITE);
        text(dc, 500, 460, Graphics.FONT_XTINY, unitOf(DISTANCE, mUnits) + " to go on this leg", GREY);
        text(dc, 290, 580, Graphics.FONT_XTINY, "BRG", GREY);
        text(dc, 290, 680, Graphics.FONT_MEDIUM, valueText(BEARING, mData.get(BEARING, now), mUnits),
            Graphics.COLOR_WHITE);
        var clock = System.getClockTime();
        text(dc, 710, 580, Graphics.FONT_XTINY, "ETA", GREY);
        text(dc, 710, 680, Graphics.FONT_MEDIUM,
            arrivalText(clock.hour * 3600 + clock.min * 60 + clock.sec, mData.get(TIME_TO_GO, now)),
            Graphics.COLOR_WHITE);
        crossTrack(dc, mData.get(CROSS_TRACK, now));
    }

    // How far off the leg: a marker on a bar, the line at its middle, the ends at a quarter of a
    // mile or half a kilometre.
    private function crossTrack(dc as Graphics.Dc, off as Float?) as Void {
        var middle = dc.getWidth() / 2;
        var half = dc.getWidth() * 28 / 100;
        var y = dc.getHeight() * 81 / 100;
        dc.setColor(Graphics.COLOR_DK_GRAY, Graphics.COLOR_TRANSPARENT);
        dc.fillRectangle(middle - half, y - 3, 2 * half, 6);
        dc.setColor(Graphics.COLOR_WHITE, Graphics.COLOR_TRANSPARENT);
        dc.fillRectangle(middle - 2, y - 14, 4, 28);
        if (off != null) {
            var end = mUnits.kilometres ? 500.0 : 463.0;
            var part = off / end;
            part = part > 1.0 ? 1.0 : (part < -1.0 ? -1.0 : part);
            // The marker is the boat: right of the line when the error is to the right.
            dc.setColor(Graphics.COLOR_YELLOW, Graphics.COLOR_TRANSPARENT);
            dc.fillCircle(middle + (half * part).toNumber(), y, 10);
        }
        var unit = off == null ? "" : " " + unitOf(CROSS_TRACK, mUnits);
        var value = valueText(CROSS_TRACK, off, mUnits);
        var side = value.find(" ");
        // The unit goes between the number and the side.
        value = side == null ? value + unit
            : value.substring(0, side) + unit + value.substring(side, value.length());
        text(dc, 500, 900, Graphics.FONT_XTINY, "XTE " + value, GREY);
    }
}

// Only the boat says that there is no course: a lost position or a lost link does not.
function saysNoCourse(course as Float?) as Boolean {
    return course != null && course == 0.0;
}

// The least and the most of the points that are there; null with none.
function leastAndMost(line as Array) as Array<Float>? {
    var range = null as Array<Float>?;
    for (var i = 0; i < line.size(); i++) {
        var value = line[i] as Float?;
        if (value == null) {
            continue;
        }
        if (range == null) {
            range = [value, value] as Array<Float>;
        } else if (value < range[0]) {
            range[0] = value;
        } else if (value > range[1]) {
            range[1] = value;
        }
    }
    return range;
}
