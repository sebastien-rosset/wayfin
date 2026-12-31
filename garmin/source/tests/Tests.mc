import Toybox.Lang;
import Toybox.Test;

// Unit tests, built only with `test:garmin` and run in the simulator.

(:test)
function elapsedHasTwoDigitSeconds(logger as Test.Logger) as Boolean {
    return formatElapsed(0).equals("0:00") && formatElapsed(187).equals("3:07")
        && formatElapsed(3600).equals("60:00");
}

(:test)
function onePressDoesNotStop(logger as Test.Logger) as Boolean {
    return !new TwoPresses(3000).press(0);
}

(:test)
function twoClosePressesStop(logger as Test.Logger) as Boolean {
    var presses = new TwoPresses(3000);
    presses.press(1000);
    return presses.press(3999);
}

(:test)
function aLatePressStartsOver(logger as Test.Logger) as Boolean {
    var presses = new TwoPresses(3000);
    presses.press(1000);
    return !presses.press(4000) && presses.press(4100);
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
