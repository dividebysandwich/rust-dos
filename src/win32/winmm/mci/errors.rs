//! The texts of the errors, as mciGetErrorStringA and MMSYSTEM's
//! mciGetErrorString give them on Windows 98 SE
//! (fixtures/probe-mciexecute).

/// The text of `error`: None where Windows has none, for which
/// mciGetErrorString fails.
pub fn error_string(error: u32) -> Option<String> {
    // A driver's own errors, from 512 on, have the text of 278.
    let error = if error >= 512 { 278 } else { error };
    if error == 0 {
        return Some("The specified command was carried out.".to_string());
    }
    let i = TEXTS.binary_search_by_key(&error, |t| t.0).ok()?;
    Some(format!("MMSYSTEM{error:03} {}", TEXTS[i].1))
}

/// Each text after its "MMSYSTEMnnn ". The spelling is Windows'.
#[rustfmt::skip]
const TEXTS: &[(u32, &str)] = &[
    (1, "Undefined external error."),
    (2, "A device ID has been used that is out of range for your system."),
    (3, "The driver was not enabled."),
    (4, "The specified device is already in use. Wait until it is free, and then try again."),
    (5, "The specified device handle is invalid."),
    (6, "There is no driver installed on your system."),
    (7, "There is not enough memory available for this task. Quit one or more programs, and then \
        try again."),
    (8, "This function is not supported. Use the Capabilities function to determine what this \
        driver supports."),
    (9, "An error number was specified that is not defined in the system."),
    (10, "An invalid flag was passed to a system function."),
    (11, "An invalid parameter was passed to a system function."),
    (12, "Handle being used simultaneously on another thread (eg callback)."),
    (13, "Specified alias not found in WIN.INI."),
    (14, "The registry database is corrupt."),
    (15, "The specified registry key was not found."),
    (16, "The registry could not be opened or could not be read."),
    (17, "The registry could not be written to."),
    (18, "The specified registry key could not be deleted."),
    (19, "The specified registry key value could not be found."),
    (20, "The driver did not generate a valid OPEN callback."),
    (32, "The specified format cannot be translated or supported. Use the Capabilities function \
        to view supported formats."),
    (33, "Media data is still playing. Reset the device, or wait until the data is finished \
        playing."),
    (34, "The wave header was not prepared. Use the Prepare function to prepare the header, and \
        then try again."),
    (35, "Cannot open the device without using the WAVE_ALLOWSYNC flag. Use the flag, and then \
        try again."),
    (64, "The MIDI header was not prepared. Use the Prepare function to prepare the header, and \
        then try again."),
    (65, "Media data is still playing. Reset the device, or wait until the data is finished \
        playing."),
    (66, "There are no instruments defined for MIDI mapper. Use the MIDI tab in 'Multimedia \
        Properties' to set up instruments."),
    (67, "The port is transmitting data to the device. Wait until the data has been transmitted, \
        and then try again."),
    (69, "The MIDI Instrument Description File (.IDF) is invalid. For more information, contact \
        the file's manufacturer."),
    (70, "A MIDI call was made which is invalid with the current open mode. Reopen the device \
        with the correct mode."),
    (71, "Driver condition - do not callback this input event"),
    (257, "Invalid MCI device ID. Use the ID returned when opening the MCI device."),
    (259, "The command parameter used is not defined in the MCI command set."),
    (261, "The command used is not a valid MCI command."),
    (262, "There is a problem with your media device. Make sure it is working properly or \
        contact the device manufacturer."),
    (263, "This is not a registered MCI device."),
    (264, "There is not enough memory available for this task. Quit one or more programs, and \
        then try again."),
    (265, "This alias is already in use by this program. Use a unique alias rather than the \
        device name."),
    (266, "The device could not be loaded. Verify that the driver is installed correctly."),
    (267, "The command string is empty."),
    (268, "The output string was too large to fit in the return buffer. Increase the size of the \
        buffer."),
    (269, "The specified command requires a character-string parameter. Please provide one."),
    (270, "The integer entered is invalid for this command. Please enter a number."),
    (271, "The device driver returned an invalid return type. To obtain a new driver, contact \
        the device manufacturer."),
    (272, "There is a problem with the device driver. Check with the device manufacturer about \
        obtaining a new driver."),
    (273, "The specified command is missing a paramter. Please enter one."),
    (274, "The MCI device you are using does not support the specified command."),
    (275, "Cannot find the specified file. Make sure the path and filename are correct."),
    (276, "The device driver is not ready. Wait a minute and try again."),
    (277, "A problem occurred in initializing MCI. Try restarting Windows."),
    (278, "This is a driver specific error and the driver is closed. Try the command again."),
    (279, "Use a specific device name for this command."),
    (280, "Errors occurred in more than one device. Specify each command and device separately \
        to determine which devices caused the errors."),
    (281, "This file could not be played. Check the filename or install a driver that supports \
        this type of file."),
    (282, "The parameter is out of range for the specified command."),
    (284, "The specified parameters cannot be used together."),
    (286, "Cannot save the specified file. Make sure you have enough disk space or are still \
        connected to the network."),
    (287, "Cannot find the specified device. Make sure it is installed or that the device name \
        is spelled correctly."),
    (288, "The specified device is now being closed. Wait a few seconds, and then try again."),
    (289, "The specified alias is already being used in this application. Use a unique alias."),
    (290, "The constant used is invalid for this command."),
    (291, "The device driver is already in use. To share it, use the 'shareable' parameter with \
        each 'open' command."),
    (292, "The specified command requires an alias, file, driver, or device name. Please supply \
        one."),
    (293, "The specified value for the time format is invalid. Refer to the MCI documentation \
        for valid formats."),
    (294, "A closing double-quotation mark is missing from the parameter value. Please supply \
        one."),
    (295, "A parameter or value was specified twice. Only specify it once."),
    (296, "The file cannot be played on the specified MCI device. The file may be corrupt, or \
        not in the correct format."),
    (297, "A null parameter block was passed to MCI."),
    (298, "Cannot save an unnamed file. Supply a filename."),
    (299, "You must specify an alias when using the 'new' parameter."),
    (300, "Cannot use the 'notify' flag with auto-opened devices."),
    (301, "Cannot use a filename with the specified device."),
    (302, "Cannot carry out the commands in the order specified. Correct the command sequence, \
        and then try again."),
    (303, "Cannot carry out this command on an auto-opened device. Wait until the device is \
        closed, and then try again."),
    (304, "The filename is invalid."),
    (305, "Cannot specify extra characters after a string enclosed in quotation marks."),
    (306, "This device is not installed. To install a new driver, double-click the Add New \
        Hardware icon in Control Panel."),
    (307, "Cannot access the specified file or MCI device. Try changing directories or \
        restarting your computer."),
    (308, "Cannot access the specified file or MCI device because the application cannot change \
        directories."),
    (309, "Cannot access specified file or MCI device because the application cannot change \
        drives."),
    (310, "Specify a device or driver name that is less than 79 characters."),
    (311, "Specify a device or driver name that is less than 69 characters."),
    (312, "The specified command requires a numeric parameter. For example, 'play to 10'. Please \
        provide one."),
    (320, "All wave devices that can play files in this format are in use. Try again when a wave \
        device is free."),
    (321, "The current wave device is in use. Wait until the device is free, and then try again."),
    (322, "All wave devices that can record files in this format are in use. Try again when a \
        wave device is free."),
    (323, "The current wave device is in use. Wait until the device is free, and then try again."),
    (324, "The playback device is in use. Wait until it is finished, and try again."),
    (325, "The recording device is in use. Wait until it is finished, and try again."),
    (326, "No wave device that can play files in the current format is installed."),
    (327, "This device cannot recognize the current file format. Select a different device, and \
        then try again."),
    (328, "No wave device that can record files in the current format is installed."),
    (329, "This device cannot recognize the current file format. Select a different device, and \
        then try again."),
    (336, "Cannot use the song-pointer time format and the SMPTE time-format together."),
    (337, "The specified MIDI device is already in use. Wait until it is free, and then try \
        again."),
    (338, "This device is not installed. To install a new driver, double- click the Add New \
        Hardware icon in Control Panel."),
    (346, "There is no display window."),
    (347, "Could not create or use window."),
    (348, "Cannot read this file. Make sure the file hasn't been deleted, or check your disk or \
        network connection."),
    (349, "Cannot write to the specified file. Make sure you have enough disk space or are still \
        connected to the network."),
    (350, "This CD disc does not contain a universal product code."),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows 98 SE gives at the table's edges: no text for a gap,
    /// 278's for a driver's own error, and no number for success.
    #[test]
    fn the_texts_are_windows_98s() {
        let text = |e| error_string(e).unwrap_or_default();
        assert_eq!(text(0), "The specified command was carried out.");
        assert_eq!(text(3), "MMSYSTEM003 The driver was not enabled.");
        assert_eq!(
            text(275),
            "MMSYSTEM275 Cannot find the specified file. Make sure the path and filename are correct."
        );
        assert_eq!(error_string(283), None);
        assert_eq!(error_string(351), None);
        assert_eq!(text(9999), text(278));
        assert!(TEXTS.is_sorted_by_key(|t| t.0));
    }
}
