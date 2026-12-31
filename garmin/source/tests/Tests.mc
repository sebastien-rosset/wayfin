import Toybox.Application.Storage;
import Toybox.Lang;
import Toybox.Test;

// Unit tests, built only with `test:garmin` and run in the simulator.

(:test)
function elapsedHasTwoDigitSeconds(logger as Test.Logger) as Boolean {
    return formatElapsed(0).equals("0:00") && formatElapsed(187).equals("3:07")
        && formatElapsed(3600).equals("60:00");
}

(:test)
function aStoppedSessionIsNotShownAsRecording(logger as Test.Logger) as Boolean {
    return statusText(true, true, false, 5).equals("REC 0:05")
        && statusText(true, false, false, 5).equals("STOPPED")
        && statusText(true, false, true, 5).equals("Not saved")
        && statusText(false, false, false, 0).equals("START to record");
}

// SPEC-0232, criterion 2.
(:test)
function aWindowIsItsMeanHeldToTwoBytes(logger as Test.Logger) as Boolean {
    return meanOfTwoBytes([1, 2, 4, 99], 0, 3, 1) == 2
        && meanOfTwoBytes([-1.25, -1.25], 0, 2, 10) == -13
        && meanOfTwoBytes([40000], 0, 1, 1) == 32767
        && meanOfTwoBytes([-40000], 0, 1, 1) == -32768;
}

// SPEC-0232, criterion 2.
(:test)
function aRecordIsTwentyBytesLittleEndian(logger as Test.Logger) as Boolean {
    var bytes = encodeRecord(37, 0x1234, 0x60000001, 5, [1, -2, 1000, -32768, 32767, 0]);
    var expected = [37, 0x34, 0x12, 1, 0, 0, 0x60, 5,
        1, 0, 0xfe, 0xff, 0xe8, 3, 0, 0x80, 0xff, 0x7f, 0, 0];
    var same = bytes.size() == expected.size();
    for (var i = 0; same && i < expected.size(); i++) {
        same = bytes[i] == expected[i];
    }
    return same;
}

function numbered(sequence as Number) as ByteArray {
    return encodeRecord(1, sequence, 100, 0, [0, 0, 0, 0, 0, 0]);
}

// SPEC-0232, criterion 3.
(:test)
function aFullQueueDropsTheOldestAndSendsOldestFirst(logger as Test.Logger) as Boolean {
    var queue = new Queue(3);
    for (var i = 0; i < 5; i++) {
        queue.add(numbered(i));
    }
    var first = queue.next();
    var second = queue.next();
    return queue.size() == 3 && first != null && first[1] == 2 && first[7] == 0x80
        && second != null && second[1] == 3 && second[7] == 0;
}

// SPEC-0232, criterion 4.
(:test)
function onlyWhatIsConfirmedIsDroppedAndTheRestIsSentAgain(logger as Test.Logger) as Boolean {
    var queue = new Queue(8);
    queue.add(numbered(65535));
    queue.add(numbered(0));
    queue.add(numbered(1));
    while (queue.next() != null) {
    }
    var none = queue.confirm(30) == 0 && queue.size() == 3;
    var two = queue.confirm(0) == 2 && queue.size() == 1;
    queue.rewind();
    var again = queue.next();
    return none && two && again != null && again[1] == 1 && again[7] == 0x80;
}

// SPEC-0232, criterion 5.
(:test)
function theLinkSaysItsStateAndWhatWaits(logger as Test.Logger) as Boolean {
    return linkText("connected", 3).equals("connected, 3 waiting");
}

// Whether a value is there and between the bounds. The parameters are typed, and the null check is
// kept in here: narrowing several values in one long `&&` chain exhausts the type checker's memory.
function isBetween(value as Float?, low as Float, high as Float) as Boolean {
    return value != null && value > low && value < high;
}

// SPEC-0235, criteria 4 and 7: a message's values in SI, unknown numbers ignored.
(:test)
function valuesAreReadFromAMessage(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    data.take([1, 6, 0x45, 0x01, 0, 99, 1, 0, 0, 1, 0xef, 0xfc, 0xff]b, 100);
    var speed = data.get(SOG, 100);
    var angle = data.get(AWA, 100);
    data.take([9, 1, 2]b, 100);
    data.take([1]b, 100);
    return isBetween(speed, 3.249, 3.251) && isBetween(angle, -0.786, -0.784)
        && data.get(99, 100) == null && data.get(DEPTH, 100) == null;
}

// SPEC-0235, criterion 5.
(:test)
function aValueNotHeardForThreeSecondsIsGone(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    data.take([1, 6, 100, 0, 0]b, 1000);
    data.take([2, 0x4d, 0x61, 0x72, 0x6b]b, 1000);
    var heard = data.get(SOG, 3999) != null && data.name(3999).equals("Mark");
    return heard && data.get(SOG, 4000) == null && data.name(4000).equals("")
        && valueText(SOG, null, new Units(false, false)).equals("--");
}

// SPEC-0235, criterion 4.
(:test)
function valuesAreShownInTheirUnits(logger as Test.Logger) as Boolean {
    var units = new Units(false, false);
    return valueText(SOG, 3.807, units).equals("7.4")
        && valueText(AWA, -0.593, units).equals("34° P")
        && valueText(TWA, 0.838, units).equals("48° S")
        && valueText(BEARING, -0.838, units).equals("312°")
        && valueText(DEPTH, 12.3, units).equals("12.3")
        && valueText(DEPTH, 12.192, new Units(true, false)).equals("40.0")
        && valueText(DISTANCE, 23705.6, units).equals("12.8")
        && valueText(CROSS_TRACK, 148.0, units).equals("0.08 R")
        && valueText(TIME_TO_GO, 3900.0, units).equals("1h05")
        && arrivalText(15 * 3600, 2520.0).equals("15:42");
}

// SPEC-0235, criteria 1 and 2.
(:test)
function aNewInstallHasFourPagesThenTheStatus(logger as Test.Logger) as Boolean {
    var pages = new Pages(validPages(null));
    var kinds = [];
    while (pages.current() != null) {
        kinds.add((pages.current() as Dictionary)["k"]);
        pages.next();
    }
    pages.next();
    var first = pages.index() == 0;
    pages.previous();
    return first && pages.current() == null && kinds.toString().equals([0, 1, 2, 3].toString());
}

// SPEC-0235, criteria 3 and 9: what a choice does, and what of a kept list is used.
(:test)
function aChoiceChangesThePageAndABadListIsNotUsed(logger as Test.Logger) as Boolean {
    var pages = new Pages(defaultPages());
    pages.next();
    apply(pages, PICK_VALUE, DEPTH_KEEL);
    apply(pages, PICK_ADD_VALUE, COG);
    var values = (pages.current() as Dictionary)["v"] as Array<Number>;
    var changed = values[0] == DEPTH_KEEL && values.size() == 4 && values[3] == COG;
    apply(pages, PICK_ADD_PAGE, KIND_TREND);
    var added = pages.index() == 2 && pages.size() == 5;
    pages.remove();
    return changed && added && pages.size() == 4
        && validPages([{"k" => 7}]).size() == 4
        && validPages([{"k" => KIND_TREND, "v" => [AWA], "m" => 30}]).size() == 4
        && validPages([{"k" => KIND_WIND}]).size() == 1;
}

// SPEC-0235, criterion 6.
(:test)
function aTrendHasAPointEveryHalfMinuteAndGaps(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    var trends = new Trends();
    data.take([1, 4, 100, 0, 0]b, 0);
    trends.sample(data, [TWS], 0);
    trends.sample(data, [TWS], 29000);
    trends.sample(data, [TWS], 30000);
    var line = trends.line(TWS, 10);
    var two = line.size() == 2 && line[0] != null && line[1] == null;
    for (var i = 2; i < 130; i++) {
        trends.sample(data, [TWS], i * 30000);
    }
    return two && trends.line(TWS, 60).size() == 120 && trends.line(TWS, 10).size() == 20;
}

// SPEC-0235, criterion 8.
(:test)
function noCourseIsSaidOnlyWhenTheBoatSaysSo(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    var unknown = !saysNoCourse(data.get(COURSE, 0));
    data.take([1, 22, 0, 0, 0]b, 0);
    var none = saysNoCourse(data.get(COURSE, 0));
    data.take([1, 22, 1, 0, 0]b, 0);
    return unknown && none && !saysNoCourse(data.get(COURSE, 0));
}

// SPEC-0235, criterion 6: a value no page names any more keeps no old line.
(:test)
function aTrendNoLongerNamedIsForgotten(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    var trends = new Trends();
    data.take([1, 4, 100, 0, 0]b, 0);
    trends.sample(data, [TWS], 0);
    trends.sample(data, [SOG], 30000);
    trends.sample(data, [TWS], 60000);
    return trends.line(TWS, 10).size() == 1;
}

// SPEC-0235, criterion 3: what is saved is what is used after the app is opened again.
(:test)
function savedPagesAreReadBack(logger as Test.Logger) as Boolean {
    var before = Storage.getValue("pages");
    var pages = new Pages([newPage(KIND_WIND), newPage(KIND_NEXT)] as Array<Dictionary>);
    pages.save();
    var read = validPages(Storage.getValue("pages"));
    Storage.setValue("pages", before);
    return read.size() == 2 && read[1]["k"] == KIND_NEXT;
}

// SPEC-0235, criterion 10: a value from a replayed log is marked, until a live one takes its place
// or it is gone.
(:test)
function aReplayedValueIsMarked(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    data.take([3, 6, 100, 0, 0]b, 1000);
    var marked = data.replayed(1500) && data.get(SOG, 1500) != null;
    var gone = !data.replayed(1000 + STALE);
    data.take([1, 6, 100, 0, 0]b, 2000);
    return marked && gone && !data.replayed(2000);
}

// SPEC-0235, criterion 10: a trend never draws replayed and live points in one line.
(:test)
function aTrendDoesNotMixReplayedAndLive(logger as Test.Logger) as Boolean {
    var data = new BoatData();
    var trends = new Trends();
    var numbers = [SOG] as Array<Number>;
    data.take([3, 6, 100, 0, 0]b, 0);
    trends.sample(data, numbers, 0);
    var marked = trends.replayed();
    data.take([1, 6, 100, 0, 0]b, TREND_EVERY);
    trends.sample(data, numbers, TREND_EVERY);
    return marked && !trends.replayed() && trends.line(SOG, 10).size() == 1;
}

// SPEC-0236, criterion 1: a button held for a second is a hold, once, and not also a press.
(:test)
function aButtonHeldASecondIsAHoldAndNotAPress(logger as Test.Logger) as Boolean {
    var button = new Hold(1000);
    button.press(5000);
    var early = button.held(5999);
    var held = button.held(6000);
    var again = button.held(6100);
    return !early && held && !again && button.release(6200) == RELEASE_NOTHING;
}

// SPEC-0236, criteria 1 and 2: a shorter one is a press; a late timer still counts as a hold.
(:test)
function aShortButtonIsAPress(logger as Test.Logger) as Boolean {
    var button = new Hold(1000);
    var unpressed = button.release(10) == RELEASE_NOTHING;
    button.press(100);
    var press = button.release(1099) == RELEASE_PRESS;
    button.press(2000);
    var hold = button.release(3000) == RELEASE_HOLD;
    return unpressed && press && hold && !button.held(4000);
}

// A session that only remembers what it was told.
class FakeSession {
    var running as Boolean = false;
    var told as Array<String> = [] as Array<String>;

    function start() as Boolean {
        running = true;
        told.add("start");
        return true;
    }

    function stop() as Boolean {
        running = false;
        told.add("stop");
        return true;
    }

    function save() as Boolean {
        told.add("save");
        return true;
    }

    function discard() as Boolean {
        told.add("discard");
        return true;
    }

    function isRecording() as Boolean {
        return running;
    }
}

// SPEC-0236, criteria 2 and 3: a press stops at once; Resume, Save and Discard act on it.
(:test)
function aStoppedRecordingIsResumedSavedOrDiscarded(logger as Test.Logger) as Boolean {
    var session = new FakeSession();
    var recorder = new Recorder();
    recorder.hold(session);
    recorder.stop();
    var stopped = recorder.hasRecording() && !recorder.isRecording();
    recorder.resume();
    var resumed = recorder.isRecording();
    recorder.stop();
    recorder.save();
    var saved = !recorder.hasRecording();
    var other = new FakeSession();
    recorder.hold(other);
    recorder.stop();
    recorder.discard();
    return stopped && resumed && saved && !recorder.hasRecording()
        && session.told.toString().equals(["start", "stop", "start", "stop", "save"].toString())
        && other.told.toString().equals(["start", "stop", "discard"].toString());
}

// SPEC-0236, criterion 2: what a press does.
(:test)
function aPressStartsOrStopsOrAsks(logger as Test.Logger) as Boolean {
    return pressDoes(false, false) == PRESS_STARTS
        && pressDoes(true, true) == PRESS_STOPS
        && pressDoes(true, false) == PRESS_ASKS;
}

// SPEC-0236, criteria 1, 4 and 5: each change goes to at the helm, then off it, with one buzz or two.
(:test)
function theHelmMarkGoesBetweenAtAndOff(logger as Test.Logger) as Boolean {
    var helm = new Helm();
    var first = helm.state == HELM_NOT_SAID && helmText(helm.state).equals("");
    helm.change();
    var at = helm.state == HELM_AT && helmText(helm.state).equals("At helm") && buzzes(helm.state) == 1;
    helm.change();
    var off = helm.state == HELM_OFF && helmText(helm.state).equals("Off helm") && buzzes(helm.state) == 2;
    helm.change();
    return first && at && off && helm.state == HELM_AT;
}

// SPEC-0236, criterion 5: the state is on the line that tells of the link, when there is one.
(:test)
function theTopLineSaysTheHelmAndTheLink(logger as Test.Logger) as Boolean {
    return topLine(HELM_NOT_SAID, "connected").equals("")
        && topLine(HELM_AT, "connected").equals("At helm")
        && topLine(HELM_NOT_SAID, "searching").equals("searching")
        && topLine(HELM_OFF, "searching").equals("Off helm, searching");
}

// SPEC-0236, criterion 6: a record carries the state, and keeps it while it waits to be sent.
(:test)
function aRecordCarriesTheHelmMark(logger as Test.Logger) as Boolean {
    var record = encodeRecord(1, 2, 100, markedTenth(5, HELM_OFF), [0, 0, 0, 0, 0, 0]);
    var queue = new Queue(2);
    queue.add(record);
    var sent = queue.next();
    return record[7] == 0x25 && markedTenth(9, HELM_AT) == 0x19 && markedTenth(3, HELM_NOT_SAID) == 3
        && sent != null && sent[7] == 0xa5;
}
