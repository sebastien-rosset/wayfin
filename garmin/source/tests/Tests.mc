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
