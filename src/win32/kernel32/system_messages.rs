//! The texts of the system's messages, which FormatMessageA gives with
//! FORMAT_MESSAGE_FROM_SYSTEM.
//!
//! The ids are those that Windows 98 SE has a message for, and Windows 95
//! OSR2.5 has the same (`fixtures/probe-system-messages`). The texts are
//! written for rust-dos in our own words, so they differ from Windows'.
//! A text has to say all that Windows' message says: what failed, on what,
//! why, what to do about it, and the inserts (%1 to %3) in their roles. A
//! new entry is written in the same way, never copied from Windows or from
//! Wine.

/// The messages by their ids, in order, without the line end that
/// FormatMessageA adds. The ids are the Win32 errors', then the HRESULTs'
/// of OLE and COM; `message::system_text` gives the HRESULTs of the Win32
/// errors (8007xxxxh), which have the same texts.
pub(super) const MESSAGES: &[(u32, &str)] = &[
    (0, "Success: the request finished without an error."),
    (1, "The requested function is not a correct one."),
    (2, "No file with the specified name could be found."),
    (3, "No path with the specified name could be found."),
    (4, "The system was unable to open the file."),
    (5, "Permission was not given, so access was refused."),
    (6, "The supplied handle is not valid."),
    (
        7,
        "The control blocks that manage memory have been wrecked.",
    ),
    (8, "There is too little memory to carry out this command."),
    (9, "The address given for a memory control block is bad."),
    (10, "The environment is wrong."),
    (
        11,
        "The program could not be loaded because its format is wrong.",
    ),
    (12, "The supplied access code is not valid."),
    (13, "The data supplied is not valid."),
    (14, "There is too little memory to finish this operation."),
    (15, "No drive with the specified name could be found."),
    (16, "It is not possible to remove the directory."),
    (
        17,
        "The file cannot be moved from its disk drive onto a different one.",
    ),
    (18, "No further files are left."),
    (19, "Write protection is on for this storage medium."),
    (20, "No device with the specified name could be found."),
    (21, "This device is not in a ready state."),
    (22, "The device was given a command that it does not know."),
    (
        23,
        "A cyclic redundancy check (CRC) detected an error in the data.",
    ),
    (24, "A program sent a command that has the wrong length."),
    (
        25,
        "The drive is unable to find a particular track or area on the disk.",
    ),
    (
        26,
        "It is not possible to access the given disk or diskette.",
    ),
    (27, "The drive was unable to find the requested sector."),
    (28, "There is no paper left in the printer."),
    (29, "Writing to the specified device failed."),
    (30, "Reading from the specified device failed."),
    (
        31,
        "A hardware device connected to the computer is not working.",
    ),
    (
        32,
        "This process cannot get at the file because some other process has it in use.",
    ),
    (
        33,
        "This process cannot get at the file because some other process has locked part of it.",
    ),
    (
        34,
        "This drive has an incorrect diskette in it. Put diskette %2, whose volume serial number is %3, in drive %1.",
    ),
    (36, "The number of files open for sharing is too high."),
    (38, "The end of the file was reached."),
    (39, "There is no room at all left on the disk."),
    (50, "The network does not support this kind of request."),
    (51, "The remote computer cannot be used right now."),
    (52, "The same name is present twice on the network."),
    (53, "No such network path could be found."),
    (54, "The network reports that it is busy."),
    (
        55,
        "The given network resource or device has stopped being available.",
    ),
    (
        56,
        "The limit on the number of network BIOS commands was hit.",
    ),
    (57, "A network adapter had a hardware error."),
    (
        58,
        "The specified server is unable to carry out what was requested of it.",
    ),
    (59, "A network error of an unexpected kind happened."),
    (60, "The adapter at the remote end is incompatible."),
    (61, "The print queue has no room left."),
    (
        62,
        "The server has no space available for storing the file that is waiting to print.",
    ),
    (
        63,
        "Your file was deleted while it was waiting in the print queue.",
    ),
    (64, "The given network name has stopped being available."),
    (65, "The network refused access."),
    (66, "This is the wrong type of network resource."),
    (67, "No such network name could be found."),
    (
        68,
        "There are too many names for the network adapter card of this computer.",
    ),
    (
        69,
        "The limit on the number of network BIOS sessions was passed.",
    ),
    (
        70,
        "The remote server is either paused or still starting up.",
    ),
    (
        71,
        "The remote computer already has as many connections as it can accept, so it takes no more right now.",
    ),
    (72, "The given printer or disk device is in a paused state."),
    (80, "The file is already there."),
    (82, "It was not possible to create the file or directory."),
    (83, "Interrupt 24h (INT 24) reported a failure."),
    (
        84,
        "The memory needed to handle this request is not available.",
    ),
    (85, "This local device name is already taken."),
    (86, "The given network password is wrong."),
    (87, "A parameter is wrong."),
    (88, "Writing to the network failed."),
    (
        89,
        "The system is unable to start one more process right now.",
    ),
    (100, "One more system semaphore cannot be created."),
    (101, "Another process owns the exclusive semaphore."),
    (102, "The semaphore is set, so it cannot be closed."),
    (
        103,
        "It is not possible to set the semaphore one more time.",
    ),
    (
        104,
        "It is not possible to request an exclusive semaphore during an interrupt.",
    ),
    (
        105,
        "The former owner of this semaphore has ceased to own it.",
    ),
    (106, "Put in the diskette that belongs to drive %1."),
    (
        107,
        "The program was stopped because the alternate diskette was not inserted.",
    ),
    (108, "Another process is using the disk or has it locked."),
    (109, "The pipe was terminated."),
    (
        110,
        "The system is unable to open the specified device or file.",
    ),
    (111, "The name of the file exceeds the permitted length."),
    (112, "The disk has too little free space."),
    (113, "The supply of internal file identifiers is used up."),
    (
        114,
        "The internal file identifier given as the target is wrong.",
    ),
    (117, "The application made a wrong IOCTL call."),
    (
        118,
        "The parameter value given for the switch that turns verify-on-write on or off is wrong.",
    ),
    (119, "This system does not support the requested command."),
    (120, "This function works only in Win32 mode."),
    (
        121,
        "The time allowed for waiting on the semaphore has run out.",
    ),
    (
        122,
        "A system call was given a data buffer that is not big enough.",
    ),
    (
        123,
        "A file name, directory name or volume label has a syntax error.",
    ),
    (124, "The level given for the system call is wrong."),
    (125, "This disk carries no volume label."),
    (126, "No module with the specified name could be found."),
    (127, "No procedure with the specified name could be found."),
    (
        128,
        "Waiting is pointless because the caller has no child processes.",
    ),
    (
        129,
        "Running the application %1 is not possible in Win32 mode.",
    ),
    (
        130,
        "The file handle belongs to an open disk partition, so the attempt to use it for something other than raw disk input/output was refused.",
    ),
    (
        131,
        "Something tried to place the file pointer ahead of the start of the file.",
    ),
    (
        132,
        "The specified device or file does not let the file pointer be set.",
    ),
    (
        133,
        "JOIN or SUBST cannot be used on this drive because drives were joined to it earlier.",
    ),
    (
        134,
        "JOIN or SUBST was tried on a drive that is already joined.",
    ),
    (
        135,
        "JOIN or SUBST was tried on a drive that is already substituted.",
    ),
    (
        136,
        "The system tried to remove a JOIN from a drive that has none.",
    ),
    (
        137,
        "The system tried to remove a SUBST from a drive that has none.",
    ),
    (
        138,
        "A JOIN of one drive to a directory on another was tried, but that other drive is itself joined.",
    ),
    (
        139,
        "A SUBST of one drive to a directory on another was tried, but that other drive is itself substituted.",
    ),
    (
        140,
        "A JOIN of one drive to a directory on another was tried, but that other drive is substituted.",
    ),
    (
        141,
        "A SUBST of one drive to a directory on another was tried, but that other drive is joined.",
    ),
    (142, "The system is unable to do a JOIN or SUBST right now."),
    (
        143,
        "A drive cannot be joined to, or substituted for, a directory that is on that very drive.",
    ),
    (
        144,
        "The directory is not located directly beneath the root directory.",
    ),
    (145, "The directory still has something in it."),
    (146, "The given path is in use by a SUBST."),
    (
        147,
        "Processing this command takes more resources than are available.",
    ),
    (148, "The given path is not usable right now."),
    (
        149,
        "JOIN or SUBST was tried on a drive, but an earlier SUBST already points at a directory on that drive.",
    ),
    (
        150,
        "Your CONFIG.SYS file lacks the information for system tracing, or tracing is not allowed.",
    ),
    (
        151,
        "The number of semaphore events given for DosMuxSemWait is wrong.",
    ),
    (
        152,
        "DosMuxSemWait did not run because the number of semaphores already set is too high.",
    ),
    (153, "DosMuxSemWait was given a wrong list."),
    (
        154,
        "The volume label you typed has more characters than the file system of the target allows.",
    ),
    (155, "It is not possible to create one more thread."),
    (
        156,
        "The process that was to receive the signal refused it.",
    ),
    (
        157,
        "The segment cannot be locked because it has already been discarded.",
    ),
    (
        158,
        "The segment was unlocked before, so it is no longer locked.",
    ),
    (159, "The address given for the thread ID is wrong."),
    (160, "DosExecPgm was given a wrong argument string."),
    (161, "The given path is not valid."),
    (162, "There is already a signal waiting."),
    (
        164,
        "The system cannot have any more threads created in it.",
    ),
    (167, "It was not possible to lock a region of the file."),
    (170, "The resource you asked for is being used."),
    (
        173,
        "A cancel request named a region for which no lock request was pending.",
    ),
    (
        174,
        "The file system is unable to change the type of a lock atomically.",
    ),
    (180, "The system found a wrong segment number."),
    (
        182,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        183,
        "The file cannot be created because one with that name is already there.",
    ),
    (186, "A wrong flag was passed."),
    (187, "No system semaphore with the given name was found."),
    (
        188,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        189,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        190,
        "Running the program %1 is not possible for the operating system.",
    ),
    (191, "Running the program %1 is not possible in Win32 mode."),
    (
        192,
        "Running the program %1 is not possible for the operating system.",
    ),
    (193, "%1 is not a proper application for Win32."),
    (
        194,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        195,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        196,
        "Running this application program is not possible for the operating system.",
    ),
    (
        197,
        "Running this application is not possible for the operating system with its present configuration.",
    ),
    (
        198,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        199,
        "Running this application program is not possible for the operating system.",
    ),
    (200, "The code segment has to be smaller than 64 KB."),
    (
        201,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        202,
        "Running the program %1 is not possible for the operating system.",
    ),
    (
        203,
        "The environment option you typed could not be found by the system.",
    ),
    (
        205,
        "Nothing in the process subtree of the command handles signals.",
    ),
    (
        206,
        "The filename, or its extension, is longer than allowed.",
    ),
    (207, "The stack for ring 2 is being used."),
    (
        208,
        "File name wildcards (* or ?) were typed wrongly, or there are too many of them.",
    ),
    (209, "A wrong signal is being posted."),
    (210, "It is not possible to set a handler for the signal."),
    (212, "The segment is locked, so it cannot be reallocated."),
    (
        214,
        "This program, or this dynamic link module, has more dynamic link modules attached to it than allowed.",
    ),
    (215, "A LoadModule call cannot be made inside another one."),
    (230, "The pipe is in a state that is not valid."),
    (231, "Every instance of the pipe is busy."),
    (232, "The pipe is in the course of closing."),
    (233, "The pipe has no process at its other end."),
    (234, "There is further data still to be had."),
    (240, "The session has been canceled."),
    (254, "The given extended attribute name was not valid."),
    (
        255,
        "The extended attributes do not agree with one another.",
    ),
    (259, "There is no further data to be had."),
    (266, "It is not possible to use the Copy API."),
    (267, "The name of the directory is not valid."),
    (275, "The buffer was too small for the extended attributes."),
    (
        276,
        "Corruption was found in the mounted file system's file of extended attributes.",
    ),
    (
        277,
        "The table file for extended attributes has no room left.",
    ),
    (278, "The given extended attribute handle is not valid."),
    (
        282,
        "The mounted file system has no support for extended attributes.",
    ),
    (
        288,
        "The caller tried to release a mutex that it does not own.",
    ),
    (298, "A semaphore was posted too many times."),
    (
        299,
        "Only a part of the ReadProcessMemory or WriteProcessMemory request was done.",
    ),
    (
        317,
        "The system could not find a message with number 0x%1 in the message file of %2.",
    ),
    (
        487,
        "An attempt to access an address failed because the address is not valid.",
    ),
    (534, "The result of the arithmetic does not fit in 32 bits."),
    (535, "The pipe has a process at its other end."),
    (
        536,
        "The pipe is still waiting until some process opens its other end.",
    ),
    (
        994,
        "Permission to access the extended attribute was refused.",
    ),
    (
        995,
        "The I/O operation was cut short because the thread exited or the application asked for it.",
    ),
    (
        996,
        "The event of an overlapped I/O operation is not signaled.",
    ),
    (
        997,
        "An overlapped I/O operation is under way and not finished yet.",
    ),
    (
        998,
        "A memory location was accessed in a way that is not valid.",
    ),
    (
        999,
        "An error happened while a memory page was being read in (inpage operation).",
    ),
    (
        1001,
        "Too many levels of recursion made the stack overflow.",
    ),
    (
        1002,
        "The window is unable to act on the message that was sent to it.",
    ),
    (1003, "This function cannot be completed."),
    (1004, "The flags are not valid."),
    (
        1005,
        "No recognized file system was found on the volume. Check that corruption of the volume is not the cause and that every file system driver needed is loaded.",
    ),
    (
        1006,
        "The open file has become invalid because its volume was changed from outside.",
    ),
    (
        1007,
        "The requested operation is ruled out while full-screen mode is on.",
    ),
    (1008, "Something referred to a nonexistent token."),
    (
        1009,
        "The database of the configuration registry is corrupted.",
    ),
    (1010, "The key of the configuration registry is not valid."),
    (1011, "Opening a key of the configuration registry failed."),
    (1012, "Reading a key of the configuration registry failed."),
    (1013, "Writing a key of the configuration registry failed."),
    (
        1014,
        "A file of the Registry database needed recovery from a log or an alternate copy, and that recovery worked.",
    ),
    (
        1015,
        "The Registry is corrupted. Either a file with Registry data has a corrupted structure, or the copy of that file in system memory is corrupted, or recovering the file failed because its log or alternate copy was missing or corrupted.",
    ),
    (
        1016,
        "An I/O operation started by the Registry failed beyond recovery. A file that holds the system's copy of the Registry could not be read, written or flushed.",
    ),
    (
        1017,
        "The system tried to load a file into the Registry, or restore it there, but the file does not have the format of Registry files.",
    ),
    (
        1018,
        "This operation is not allowed because the Registry key is already marked to be deleted.",
    ),
    (
        1019,
        "The system could not get the space it needed in a Registry log.",
    ),
    (
        1020,
        "A symbolic link cannot be created in this Registry key because the key already contains values or subkeys.",
    ),
    (
        1021,
        "A stable subkey cannot be created beneath a volatile parent key.",
    ),
    (
        1022,
        "A change notification request is completing, but the buffer of the caller does not hold its information. To find what changed, the caller has to enumerate the files itself.",
    ),
    (
        1051,
        "A stop control was sent to a service on which other running services depend.",
    ),
    (
        1052,
        "This service does not accept the requested control as a valid one.",
    ),
    (
        1053,
        "The service was asked to start or was sent a control request, and it did not answer in time.",
    ),
    (1054, "Creating a thread for the service failed."),
    (1055, "The service database has a lock on it."),
    (1056, "The service already has an instance running."),
    (
        1057,
        "The account name is not valid, or there is no such account.",
    ),
    (
        1058,
        "The specified service is disabled, so it cannot be started.",
    ),
    (1059, "The given service dependencies form a circle."),
    (
        1060,
        "There is no installed service that matches the specified one.",
    ),
    (
        1061,
        "The service is unable to take control messages right now.",
    ),
    (1062, "The service is not started."),
    (
        1063,
        "The process of the service failed to get a connection with the service controller.",
    ),
    (
        1064,
        "While handling a control request, the service ran into an exception.",
    ),
    (1065, "The specified database is not there."),
    (1066, "The service gave back an error code of its own."),
    (1067, "The process ended when it was not expected to."),
    (
        1068,
        "A service or group that this service depends on did not start.",
    ),
    (
        1069,
        "The logon of the service failed, so the service was not started.",
    ),
    (
        1070,
        "The service was started, but then hung in the start-pending state.",
    ),
    (1071, "The given lock on the service database is not valid."),
    (1072, "The specified service is marked to be deleted."),
    (1073, "The specified service is already there."),
    (
        1074,
        "The system is running right now on the last-known-good configuration.",
    ),
    (
        1075,
        "The service that this one depends on is missing or marked to be deleted.",
    ),
    (
        1076,
        "This boot was accepted earlier, and its control set already serves as the last-known-good one.",
    ),
    (
        1077,
        "Nobody has tried to start the service since the most recent boot.",
    ),
    (
        1078,
        "This name is already taken as the name or the display name of a service.",
    ),
    (1100, "The tape has come to its physical end."),
    (1101, "A filemark was reached while accessing the tape."),
    (1102, "The start of the tape or of a partition was met."),
    (
        1103,
        "The end of a file set was reached while accessing the tape.",
    ),
    (1104, "The tape holds no further data."),
    (1105, "Partitioning the tape failed."),
    (
        1106,
        "The block size in use was found to be wrong on access to the next tape in a partition that spans several volumes.",
    ),
    (
        1107,
        "While the tape was being loaded, the information on its partitions could not be found.",
    ),
    (
        1108,
        "It was not possible to lock the mechanism that ejects the media.",
    ),
    (1109, "The attempt to unload the media failed."),
    (1110, "The media in the drive has possibly been changed."),
    (1111, "A reset of the I/O bus took place."),
    (1112, "The drive is empty and has no media in it."),
    (
        1113,
        "The multi-byte code page that is the target has no counterpart for this Unicode character.",
    ),
    (
        1114,
        "The initialization routine of a dynamic link library (DLL) failed.",
    ),
    (1115, "The system is shutting down right now."),
    (
        1116,
        "No system shutdown was under way, so there was nothing to abort.",
    ),
    (
        1117,
        "The request could not be carried out because a device had an I/O error.",
    ),
    (
        1118,
        "Not one serial device was initialized successfully. The serial driver is going to unload.",
    ),
    (
        1119,
        "A device could not be opened because it shares its interrupt request line (IRQ) with other devices, and at least one of those using that IRQ was open already.",
    ),
    (
        1120,
        "One serial I/O operation completed, since the serial port got one more write (with IOCTL_SERIAL_XOFF_COUNTER getting to zero).",
    ),
    (
        1121,
        "One serial I/O operation completed, since its time-out ran out (without IOCTL_SERIAL_XOFF_COUNTER getting to zero).",
    ),
    (
        1122,
        "The floppy disk has no ID address mark that could be found.",
    ),
    (
        1123,
        "The ID field of a sector on the floppy disk does not match the track address held by the floppy disk controller.",
    ),
    (
        1124,
        "The floppy disk controller gave an error that the floppy disk driver does not know.",
    ),
    (
        1125,
        "The registers of the floppy disk controller gave results that do not agree with one another.",
    ),
    (
        1126,
        "A recalibrate was tried during hard disk access, and neither it nor its retries worked.",
    ),
    (
        1127,
        "A disk operation was tried during hard disk access, and neither it nor its retries worked.",
    ),
    (
        1128,
        "While accessing the hard disk, the disk controller had to be reset, and the reset failed as well.",
    ),
    (1129, "The physical end of the tape was met."),
    (
        1130,
        "The server has too little memory to process this command.",
    ),
    (1131, "A possible deadlock was detected."),
    (
        1132,
        "The given base address or file offset has the wrong alignment.",
    ),
    (
        1140,
        "Some other application or driver blocked the change of the system's power state.",
    ),
    (
        1141,
        "The system BIOS failed to change the power state of the system.",
    ),
    (
        1150,
        "A newer version of Windows is needed for the specified program.",
    ),
    (
        1151,
        "The specified program is neither for Windows nor for MS-DOS.",
    ),
    (
        1152,
        "The specified program can have only one instance started.",
    ),
    (
        1153,
        "The specified program was made for an older Windows version.",
    ),
    (
        1154,
        "A library file that this application needs in order to run is damaged.",
    ),
    (
        1155,
        "The specified file has no application associated with it for this operation.",
    ),
    (
        1156,
        "Sending a command to the application led to an error.",
    ),
    (
        1157,
        "A library file that this application needs in order to run could not be found.",
    ),
    (1200, "The given device name is not valid."),
    (
        1201,
        "The device is not connected right now, though its connection is a remembered one.",
    ),
    (
        1202,
        "Something tried to have a device remembered that was already remembered.",
    ),
    (
        1203,
        "None of the network providers accepted the given network path.",
    ),
    (1204, "The given network provider name is not valid."),
    (
        1205,
        "The profile of network connections could not be opened.",
    ),
    (
        1206,
        "Corruption was found in the profile of network connections.",
    ),
    (1207, "This is not a container, so it cannot be enumerated."),
    (1208, "There was an extended error."),
    (1209, "The given group name has a format that is not valid."),
    (
        1210,
        "The given computer name has a format that is not valid.",
    ),
    (1211, "The given event name has a format that is not valid."),
    (
        1212,
        "The given domain name has a format that is not valid.",
    ),
    (
        1213,
        "The given service name has a format that is not valid.",
    ),
    (
        1214,
        "The given network name has a format that is not valid.",
    ),
    (1215, "The given share name has a format that is not valid."),
    (1216, "The given password has a format that is not valid."),
    (
        1217,
        "The given message name has a format that is not valid.",
    ),
    (
        1218,
        "The given message destination has a format that is not valid.",
    ),
    (
        1219,
        "The given credentials clash with other credentials that already exist.",
    ),
    (
        1220,
        "Another session with a network server was tried, but that server already has too many sessions open.",
    ),
    (
        1221,
        "Another computer on the network already uses this name for a workgroup or domain.",
    ),
    (1222, "The network is missing or has not been started."),
    (1223, "The user canceled the operation."),
    (
        1224,
        "The requested operation cannot be done on the file because a user-mapped section of it is open.",
    ),
    (
        1225,
        "The attempt to connect over the network was turned down by the remote system.",
    ),
    (1226, "The network connection ended by an orderly close."),
    (
        1227,
        "This network transport endpoint is not free, since an address is already associated with it.",
    ),
    (
        1228,
        "This network endpoint has no address associated with it so far.",
    ),
    (
        1229,
        "Something tried to operate on a network connection that does not exist.",
    ),
    (
        1230,
        "Something tried an operation that is not valid on an active network connection.",
    ),
    (1231, "The transport is unable to reach the remote network."),
    (1232, "The transport is unable to reach the remote system."),
    (
        1233,
        "This transport protocol cannot be used with the remote system, which has no support for it.",
    ),
    (
        1234,
        "The remote system has no service running at the destination network endpoint.",
    ),
    (1235, "The request was cut short."),
    (1236, "The local system aborted the network connection."),
    (1237, "The operation could not be finished. Try it again."),
    (
        1238,
        "The server connection could not be made because this account is at its limit for connections open at the same time.",
    ),
    (
        1239,
        "The login was tried at an hour when this account is not allowed to log in.",
    ),
    (
        1240,
        "This account has no permission to log in at this station.",
    ),
    (
        1241,
        "The network address is not usable for the requested operation.",
    ),
    (
        1242,
        "A second registration of this service is refused, since the first one is still in effect.",
    ),
    (1243, "There is no service with the specified name."),
    (
        1244,
        "No authentication of the user has taken place, so the requested operation was not carried out.",
    ),
    (
        1245,
        "The user is not currently logged on to a network, so the requested operation was not carried out.",
    ),
    (
        1246,
        "The caller is asked to go on with the work under way.",
    ),
    (
        1247,
        "Initialization was tried again after it had already been done.",
    ),
    (1248, "There are no further local devices."),
    (
        1300,
        "The caller does not hold every privilege that was referred to.",
    ),
    (
        1301,
        "Some security IDs and account names were left unmapped to each other.",
    ),
    (
        1302,
        "No system quotas have been set specially for this account.",
    ),
    (
        1303,
        "There is no encryption key to be had. A well-known one was returned in its place.",
    ),
    (
        1304,
        "The complexity of the NT password is too high for converting it into a LAN Manager password. A NULL string was returned as the LAN Manager password.",
    ),
    (1305, "Nothing is known about this revision level."),
    (
        1306,
        "These two revision levels are not compatible with each other.",
    ),
    (
        1307,
        "Making this security ID the object's owner is not allowed.",
    ),
    (
        1308,
        "Making this security ID an object's primary group is not allowed.",
    ),
    (
        1309,
        "A thread that is not impersonating any client right now tried to work with an impersonation token.",
    ),
    (1310, "Disabling the group is not allowed."),
    (
        1311,
        "The logon request cannot be served because no logon server is available right now.",
    ),
    (
        1312,
        "There is no such logon session as the one given. It may have been ended earlier.",
    ),
    (1313, "There is no such privilege as the one given."),
    (1314, "The client lacks a privilege that is required."),
    (
        1315,
        "The given name is not formed as an account name should be.",
    ),
    (1316, "The specified user is already there."),
    (1317, "There is no such user as the one specified."),
    (1318, "The specified group is already there."),
    (1319, "There is no such group as the one specified."),
    (
        1320,
        "Either the given user account already belongs to the given group, or that group has a member and so cannot be deleted.",
    ),
    (
        1321,
        "The given user account does not belong to the given group account.",
    ),
    (
        1322,
        "It is not possible to delete or disable the only administration account left.",
    ),
    (
        1323,
        "The password was not updated because the value entered for the current password is wrong.",
    ),
    (
        1324,
        "The password was not updated because the new password contains something that passwords may not contain.",
    ),
    (
        1325,
        "The password was not updated because the update breaks one of the rules for updating passwords.",
    ),
    (
        1326,
        "The logon failed because the user name is not known or the password is wrong.",
    ),
    (
        1327,
        "The logon failed because of a restriction on the user's account.",
    ),
    (
        1328,
        "The logon failed because it violated the account's restriction on logon times.",
    ),
    (
        1329,
        "The logon failed because this user has no permission to log on at this computer.",
    ),
    (
        1330,
        "The logon failed because the password of the given account has expired.",
    ),
    (
        1331,
        "The logon failed because the account is disabled at present.",
    ),
    (
        1332,
        "None of the security IDs and account names were mapped to each other.",
    ),
    (
        1333,
        "One request asked for an excessive number of local user identifiers (LUIDs).",
    ),
    (
        1334,
        "The supply of local user identifiers (LUIDs) is used up.",
    ),
    (
        1335,
        "The subauthority part of the security ID is not valid for this use.",
    ),
    (
        1336,
        "The access control list (ACL) has a structure that is not valid.",
    ),
    (1337, "The security ID has a structure that is not valid."),
    (
        1338,
        "The security descriptor has a structure that is not valid.",
    ),
    (
        1340,
        "The attempt to build an ACE (access control entry) or ACL (access control list) from inheritance failed.",
    ),
    (1341, "The server is disabled at present."),
    (1342, "The server is enabled at present."),
    (
        1343,
        "The given value is not valid as an identifier authority.",
    ),
    (
        1344,
        "There is no memory left for updating security information.",
    ),
    (
        1345,
        "The given attributes are not valid, or do not go with the attributes of the entire group.",
    ),
    (
        1346,
        "A required impersonation level is missing, or the one given is not valid.",
    ),
    (
        1347,
        "A security token of the anonymous level cannot be opened.",
    ),
    (
        1348,
        "The requested class of validation information is not valid.",
    ),
    (
        1349,
        "The token is of an unsuitable type for what was tried with it.",
    ),
    (
        1350,
        "The security operation failed because the object has no security attached to it.",
    ),
    (
        1351,
        "Either a Windows NT Server computer could not be contacted, or protection on objects in the domain kept the needed information from being fetched.",
    ),
    (
        1352,
        "The server of the LSA (local security authority) or of the SAM (security account manager) was not in the right state for the security operation.",
    ),
    (
        1353,
        "The domain was not in the right state for the security operation.",
    ),
    (
        1354,
        "Only the domain's Primary Domain Controller may do this operation.",
    ),
    (1355, "There was no such domain as the one specified."),
    (1356, "The specified domain is already there."),
    (
        1357,
        "Something tried to have more domains on one server than its limit allows.",
    ),
    (
        1358,
        "A catastrophic failure of the media, or corrupted data structures on disk, kept the requested operation from being completed.",
    ),
    (
        1359,
        "The security accounts database is inconsistent internally.",
    ),
    (
        1360,
        "An access mask still held generic access types that should have been mapped to non-generic ones before.",
    ),
    (
        1361,
        "The security descriptor has the wrong format. The two formats are absolute and self-relative.",
    ),
    (
        1362,
        "Only logon processes may do the requested action, and the process that asked is not registered as one.",
    ),
    (
        1363,
        "One more logon session with this ID cannot be started because the ID is already taken.",
    ),
    (1364, "The given authentication package is not known."),
    (
        1365,
        "The logon session is in a state that does not fit the requested operation.",
    ),
    (1366, "Another logon session has this ID already."),
    (
        1367,
        "The logon request had a logon type value that is not valid.",
    ),
    (
        1368,
        "Some data has to be read from a named pipe before impersonating through it is possible.",
    ),
    (
        1369,
        "Some Registry subtree has a transaction state that does not go with the requested operation.",
    ),
    (
        1370,
        "Corruption was met inside the internal database of the security system.",
    ),
    (1371, "Built-in accounts do not allow this operation."),
    (
        1372,
        "This special built-in group does not allow the operation.",
    ),
    (
        1373,
        "The operation is not allowed on this special built-in user.",
    ),
    (
        1374,
        "The user cannot be taken out of the group because it is the primary group of that user at present.",
    ),
    (1375, "The token is already being used as a primary token."),
    (1376, "There is no such local group as the one specified."),
    (
        1377,
        "The given account name does not belong to the local group.",
    ),
    (
        1378,
        "The given account name already belongs to the local group.",
    ),
    (1379, "The specified local group is already there."),
    (
        1380,
        "The logon failed because the user does not have the right to the requested type of logon on this computer.",
    ),
    (
        1381,
        "The number of secrets stored on one system has gone over its maximum.",
    ),
    (1382, "A secret is longer than the maximum allowed."),
    (
        1383,
        "The local security authority (LSA) database is inconsistent internally.",
    ),
    (
        1384,
        "While the user was logging on, the user's security context gathered more security IDs than possible.",
    ),
    (
        1385,
        "The logon failed because the user does not have the right to the requested type of logon on this computer.",
    ),
    (
        1386,
        "Changing a user's password needs a cross-encrypted password.",
    ),
    (
        1387,
        "The new member does not exist, so adding it to the local group failed.",
    ),
    (
        1388,
        "The new member's account is of the wrong type, so adding it to the local group failed.",
    ),
    (1389, "The number of security IDs given is too high."),
    (
        1390,
        "Changing the password of this particular user needs a cross-encrypted password.",
    ),
    (1391, "The ACL has no components that can be inherited."),
    (
        1392,
        "The directory or file is corrupted and impossible to read.",
    ),
    (
        1393,
        "The structure of the disk is corrupted and impossible to read.",
    ),
    (1394, "The given logon session has no user session key."),
    (
        1395,
        "This service is licensed for a certain number of connections. No further ones are possible right now because it already has as many as it can take.",
    ),
    (1400, "The window handle is not valid."),
    (1401, "The menu handle is not valid."),
    (1402, "The cursor handle is not valid."),
    (1403, "The accelerator table handle is not valid."),
    (1404, "The hook handle is not valid."),
    (
        1405,
        "The handle given for a window-position structure for multiple windows is not valid.",
    ),
    (
        1406,
        "It is not possible to create a child window at top level.",
    ),
    (1407, "The window class could not be found."),
    (
        1408,
        "The window is not valid here because a different thread owns it.",
    ),
    (
        1409,
        "This hot key cannot be registered twice, and one registration of it is in effect now.",
    ),
    (1410, "The window class is already there."),
    (1411, "There is no such window class."),
    (1412, "Some windows of this class are still open."),
    (1413, "The index is not valid."),
    (1414, "The icon handle is not valid."),
    (
        1415,
        "Something is using window words that are private to the dialog.",
    ),
    (1416, "The identifier of the list box could not be found."),
    (1417, "There were no wildcards to be found."),
    (1418, "The thread has no open clipboard."),
    (1419, "The hot key has not been registered."),
    (1420, "The window is not a proper dialog window."),
    (1421, "The ID of the control could not be found."),
    (
        1422,
        "This message is not valid for the combo box because the combo box has no edit control.",
    ),
    (1423, "The window is something other than a combo box."),
    (1424, "The height has to stay below 256."),
    (1425, "This is not a valid handle to a device context (DC)."),
    (1426, "The type of hook procedure is not valid."),
    (1427, "The hook procedure is not valid."),
    (
        1428,
        "A non-local hook can be set only if a module handle is given.",
    ),
    (1429, "The only way to set this hook procedure is globally."),
    (
        1430,
        "Only one installation of the journal hook procedure is possible, and it is in place now.",
    ),
    (1431, "The hook procedure has not been installed."),
    (
        1432,
        "This message is not valid for a list box that allows only a single selection.",
    ),
    (
        1433,
        "LB_SETCOUNT was sent to a list box that is not of the lazy kind.",
    ),
    (1434, "This list box has no support for tab stops."),
    (
        1435,
        "An object cannot be destroyed when a different thread created it.",
    ),
    (1436, "A child window is not able to have a menu."),
    (1437, "The window comes without a system menu."),
    (1438, "The given message box style is not valid."),
    (1439, "The system-wide parameter (SPI_*) is not valid."),
    (1440, "The screen has been locked already."),
    (
        1441,
        "Every window handle in one window-position structure for multiple windows has to be of a window with the same parent.",
    ),
    (1442, "The window is something other than a child window."),
    (1443, "The GW_* command is not valid."),
    (1444, "The thread identifier is not valid."),
    (
        1445,
        "This message cannot be processed because the window it comes from is not an MDI (multiple document interface) one.",
    ),
    (1446, "A popup menu is active already."),
    (1447, "The window comes without scroll bars."),
    (1448, "The range of a scroll bar can be at most 0x7FFF."),
    (
        1449,
        "The given manner of showing or removing the window is not possible.",
    ),
    (
        1450,
        "There are too few system resources to complete the requested service.",
    ),
    (
        1451,
        "There are too few system resources to complete the requested service.",
    ),
    (
        1452,
        "There are too few system resources to complete the requested service.",
    ),
    (
        1453,
        "The quota is too small to complete the requested service.",
    ),
    (
        1454,
        "The quota is too small to complete the requested service.",
    ),
    (
        1455,
        "This operation cannot complete because the paging file is not big enough.",
    ),
    (1456, "One of the menu items could not be found."),
    (1500, "Corruption was found in the event log file."),
    (
        1501,
        "The service for event logging did not start because it was unable to open even one file for the event log.",
    ),
    (1502, "The event log file has no room left."),
    (
        1503,
        "The event log file was changed between one read and the next.",
    ),
    (1700, "This is not a valid string binding."),
    (1701, "The binding handle is of the wrong type."),
    (1702, "This is not a valid binding handle."),
    (1703, "There is no support for this RPC protocol sequence."),
    (1704, "This RPC protocol sequence is not valid."),
    (
        1705,
        "The string form of the universal unique identifier (UUID) is not valid.",
    ),
    (1706, "The endpoint has a format that is not valid."),
    (1707, "This is not a valid network address."),
    (1708, "Not one endpoint could be found."),
    (1709, "The value given for the timeout is not valid."),
    (
        1710,
        "The universal unique identifier (UUID) of the object could not be found.",
    ),
    (
        1711,
        "The universal unique identifier (UUID) of the object is already registered, so it cannot be registered again.",
    ),
    (
        1712,
        "The universal unique identifier (UUID) of the type is already registered, so it cannot be registered again.",
    ),
    (1713, "The RPC server listens already."),
    (1714, "Not one protocol sequence has been registered."),
    (1715, "The RPC server does not listen at present."),
    (1716, "The type of the manager is not known."),
    (1717, "The interface is not known."),
    (1718, "No bindings exist."),
    (1719, "No protocol sequences exist."),
    (1720, "It is not possible to create the endpoint."),
    (
        1721,
        "Completing this operation takes more resources than are available.",
    ),
    (1722, "The RPC server cannot be used at present."),
    (
        1723,
        "The RPC server has too much to do to complete this operation.",
    ),
    (1724, "These are not valid network options."),
    (1725, "This thread has no active remote procedure call."),
    (1726, "A remote procedure call ended in failure."),
    (1727, "A remote procedure call failed and was not executed."),
    (
        1728,
        "A protocol error happened in a remote procedure call (RPC).",
    ),
    (
        1730,
        "The RPC server has no support for the transfer syntax.",
    ),
    (
        1732,
        "There is no support for this type of universal unique identifier (UUID).",
    ),
    (1733, "The tag is not valid."),
    (1734, "The bounds of the array are not valid."),
    (1735, "The binding has no entry name in it."),
    (1736, "The syntax of the name is not valid."),
    (1737, "The syntax of the name is not supported."),
    (
        1739,
        "A universal unique identifier (UUID) cannot be constructed because there is no network address to build it from.",
    ),
    (1740, "The endpoint exists twice."),
    (1741, "Nothing is known about this authentication type."),
    (
        1742,
        "The maximum given for the number of calls is not big enough.",
    ),
    (1743, "The string is longer than allowed."),
    (1744, "No such RPC protocol sequence could be found."),
    (
        1745,
        "The number of the procedure lies outside the allowed range.",
    ),
    (1746, "The binding has no authentication information in it."),
    (1747, "Nothing is known about this authentication service."),
    (1748, "Nothing is known about this authentication level."),
    (1749, "This is not a valid security context."),
    (1750, "Nothing is known about this authorization service."),
    (1751, "The entry is not valid."),
    (
        1752,
        "The endpoint of the server is unable to do the operation.",
    ),
    (
        1753,
        "The endpoint mapper has no further endpoints to offer.",
    ),
    (1754, "Not one interface has been exported."),
    (1755, "The name given for the entry lacks a part."),
    (1756, "This is not a valid version option."),
    (1757, "There are no further members."),
    (1758, "Nothing exists that could be unexported."),
    (1759, "The interface could not be found."),
    (1760, "The entry is already there."),
    (1761, "The entry could not be found."),
    (1762, "The name service cannot be used at present."),
    (1763, "The address family of the network is not valid."),
    (1764, "There is no support for the requested operation."),
    (
        1765,
        "Impersonation is not possible because no security context is available for it.",
    ),
    (
        1766,
        "An internal error happened inside a remote procedure call (RPC).",
    ),
    (1767, "The RPC server tried to divide an integer by zero."),
    (1768, "An addressing error happened inside the RPC server."),
    (
        1769,
        "Floating-point arithmetic in the RPC server led to a division by zero.",
    ),
    (
        1770,
        "Floating-point arithmetic in the RPC server led to an underflow.",
    ),
    (
        1771,
        "Floating-point arithmetic in the RPC server led to an overflow.",
    ),
    (
        1772,
        "Auto handles cannot be bound because every RPC server on the list for that has been used up.",
    ),
    (
        1773,
        "The file with the character translation table could not be opened.",
    ),
    (
        1774,
        "The file with the character translation table is shorter than 512 bytes.",
    ),
    (
        1775,
        "The client gave the host a null context handle in a remote procedure call.",
    ),
    (
        1777,
        "A context handle became different while the remote procedure call was running.",
    ),
    (
        1778,
        "A remote procedure call was given binding handles that do not agree with each other.",
    ),
    (
        1779,
        "The stub cannot obtain the handle for the remote procedure call.",
    ),
    (1780, "The stub was given a null reference pointer."),
    (1781, "The value of the enumeration lies outside its range."),
    (1782, "The number of bytes given is too low."),
    (1783, "The stub got bad data."),
    (
        1784,
        "For the requested operation, the given user buffer is not a valid one.",
    ),
    (
        1785,
        "The system does not recognize this disk media, which is possibly unformatted.",
    ),
    (1786, "The workstation lacks a trust secret."),
    (
        1787,
        "The SAM database of the Windows NT Server computer has no computer account for the trust relationship of this workstation.",
    ),
    (
        1788,
        "The primary domain has a trust relationship with the trusted domain, and it failed.",
    ),
    (
        1789,
        "This workstation has a trust relationship with its primary domain, and it failed.",
    ),
    (1790, "Logging on to the network failed."),
    (
        1791,
        "This thread already has a remote procedure call under way.",
    ),
    (
        1792,
        "Somebody tried to log on while the service for network logons was not running.",
    ),
    (1793, "The user's account is past its expiration date."),
    (
        1794,
        "The redirector is being used, so it cannot be unloaded.",
    ),
    (
        1795,
        "A second installation of the specified printer driver is refused, since the first one is still in place.",
    ),
    (1796, "Nothing is known about the specified port."),
    (1797, "Nothing is known about this printer driver."),
    (1798, "Nothing is known about this print processor."),
    (1799, "The given separator file is not valid."),
    (1800, "The given priority is not valid."),
    (1801, "The name of the printer is not valid."),
    (1802, "The printer is already there."),
    (1803, "The command for the printer is not valid."),
    (1804, "The given data type is not valid."),
    (1805, "The given Environment is not valid."),
    (1806, "There are no further bindings."),
    (
        1807,
        "The account used is meant for interdomain trust. Access this server with your own global or local user account instead.",
    ),
    (
        1808,
        "The account used belongs to a computer. Access this server with your own global or local user account instead.",
    ),
    (
        1809,
        "The account used is meant for server trust. Access this server with your own global or local user account instead.",
    ),
    (
        1810,
        "For the given domain, the SID (security ID) or the name does not agree with the domain's trust information.",
    ),
    (1811, "The server is being used, so it cannot be unloaded."),
    (1812, "The given image file has no resource section in it."),
    (
        1813,
        "The image file does not have the given resource type.",
    ),
    (
        1814,
        "The image file does not have the given resource name.",
    ),
    (
        1815,
        "The image file does not have the given resource language ID.",
    ),
    (
        1816,
        "Processing this command takes more quota than is available.",
    ),
    (1817, "Not one interface has been registered."),
    (
        1818,
        "The server was changed while it was handling this call.",
    ),
    (
        1819,
        "The binding handle lacks some of the required information.",
    ),
    (1820, "Communications failed."),
    (
        1821,
        "There is no support for the requested authentication level.",
    ),
    (1822, "Not one principal name has been registered."),
    (
        1823,
        "The given error is not one of the valid Windows RPC error codes.",
    ),
    (
        1824,
        "A UUID was allocated whose validity is limited to this computer.",
    ),
    (
        1825,
        "An error happened that is specific to a security package.",
    ),
    (1826, "The thread has not been canceled."),
    (
        1827,
        "The operation is not valid on this encoding/decoding handle.",
    ),
    (1828, "The serializing package has an incompatible version."),
    (1829, "The RPC stub has an incompatible version."),
    (1898, "The member of the group could not be found."),
    (1899, "Creating the endpoint mapper database failed."),
    (
        1900,
        "The universal unique identifier (UUID) of the object is nil.",
    ),
    (1901, "The given time is not valid."),
    (1902, "The name of the paper form is not valid."),
    (1903, "The size of the paper form is not valid."),
    (
        1904,
        "Something is already waiting on the given printer handle.",
    ),
    (1905, "The given printer was deleted."),
    (1906, "The printer is in a state that is not valid."),
    (
        1907,
        "The user has to change the password before logging on for the first time.",
    ),
    (
        1908,
        "The domain controller of this domain could not be found.",
    ),
    (
        1909,
        "The account is locked out at present, and nobody may log on to it.",
    ),
    (2000, "The format of the pixels is not valid."),
    (2001, "The given driver is not valid."),
    (
        2002,
        "This operation cannot use the given class attribute or window style, which is not valid for it.",
    ),
    (
        2003,
        "There is no support for the requested metafile operation.",
    ),
    (
        2004,
        "There is no support for the requested transformation operation.",
    ),
    (
        2005,
        "There is no support for the requested clipping operation.",
    ),
    (2202, "The given user name is not valid."),
    (2250, "There is no such network connection."),
    (
        2401,
        "Some files are still open, or some requests are still pending, on this network connection.",
    ),
    (2402, "There are connections that are still active."),
    (
        2404,
        "The device cannot be disconnected because an active process is using it.",
    ),
    (3000, "The given print monitor is not known."),
    (3001, "The given printer driver is being used at present."),
    (3002, "The spool file could not be found."),
    (3003, "Nobody made a call to StartDocPrinter."),
    (3004, "Nobody made a call to AddJob."),
    (
        3005,
        "Installing the given print processor again is refused, since it is present on the system.",
    ),
    (
        3006,
        "The given print monitor is present on the system, so a second installation of it is refused.",
    ),
    (
        4000,
        "WINS ran into an error while it was handling the command.",
    ),
    (4001, "It is not possible to delete the local WINS."),
    (4002, "Importing from a file failed."),
    (
        4003,
        "The backup failed. Check whether a full backup was made earlier.",
    ),
    (
        4004,
        "The backup failed. Make sure that the directory to which the database is being backed up is the right one and is usable.",
    ),
    (4005, "The WINS database does not have the name."),
    (
        4006,
        "Replication is not allowed with a partner that has not been configured.",
    ),
    (
        6118,
        "The server list of this workgroup cannot be had at present.",
    ),
    (
        0x0003_0200,
        "The underlying file was successfully turned into a compound file.",
    ),
    (
        0x0004_0000,
        "The requested information should be taken from the registry database.",
    ),
    (
        0x0004_0001,
        "The operation worked, but the result is static.",
    ),
    (
        0x0004_0002,
        "The clipboard format is that of the Macintosh.",
    ),
    (0x0004_0100, "The drop was successful."),
    (0x0004_0101, "The drag and drop was canceled."),
    (0x0004_0102, "The default mouse cursor should be used."),
    (0x0004_0130, "The data has an identical FORMATETC."),
    (0x0004_0140, "This view is already in a frozen state."),
    (0x0004_0170, "There is no support for this FORMATETC."),
    (0x0004_0171, "The cache is the same one."),
    (0x0004_0172, "One or more caches were not updated."),
    (0x0004_0180, "The verb is not valid for this OLE object."),
    (
        0x0004_0181,
        "The verb number is a valid one, but the verb cannot be carried out at the moment.",
    ),
    (
        0x0004_0182,
        "The window handle that was passed is not valid.",
    ),
    (
        0x0004_01A0,
        "The message was too long, so part of it was cut off before it was displayed.",
    ),
    (
        0x0004_01C0,
        "The OLESTREAM could not be converted into an IStorage.",
    ),
    (0x0004_01E2, "Reducing the moniker gave the moniker itself."),
    (0x0004_01E4, "The prefix in common is this moniker."),
    (0x0004_01E5, "The prefix in common is the input moniker."),
    (0x0004_01E6, "The prefix in common is both of the monikers."),
    (
        0x0004_01E7,
        "The running object table already has this moniker registered.",
    ),
    (0x8000_0001, "This function has not been implemented."),
    (0x8000_0002, "The memory was used up."),
    (0x8000_0003, "At least one argument is not valid."),
    (
        0x8000_0004,
        "There is no support for the requested interface.",
    ),
    (0x8000_0005, "The pointer is not valid."),
    (0x8000_0006, "The handle is not valid."),
    (0x8000_0007, "The operation was cut short."),
    (
        0x8000_0008,
        "An error happened that is not specified any further.",
    ),
    (0x8000_0009, "This is a general error: access was refused."),
    (0x8000_4001, "This function has not been implemented."),
    (
        0x8000_4002,
        "There is no support for the requested interface.",
    ),
    (0x8000_4003, "The pointer is not valid."),
    (0x8000_4004, "The operation was cut short."),
    (
        0x8000_4005,
        "An error happened that is not specified any further.",
    ),
    (0x8000_4006, "Thread local storage failed."),
    (0x8000_4007, "Getting the shared memory allocator failed."),
    (0x8000_4008, "Getting the memory allocator failed."),
    (0x8000_4009, "Initializing the class cache failed."),
    (0x8000_400A, "Initializing the RPC services failed."),
    (
        0x8000_400B,
        "The channel control in thread local storage cannot be set.",
    ),
    (
        0x8000_400C,
        "The channel control in thread local storage could not be allocated.",
    ),
    (
        0x8000_400D,
        "The memory allocator supplied by the user cannot be accepted.",
    ),
    (
        0x8000_400E,
        "The mutex of the OLE service is already there.",
    ),
    (
        0x8000_400F,
        "The file mapping of the OLE service is already there.",
    ),
    (
        0x8000_4010,
        "A view of the file could not be mapped for the OLE service.",
    ),
    (0x8000_4011, "An attempt to start the OLE service failed."),
    (
        0x8000_4012,
        "CoInitialize was called a second time while in single-threaded mode.",
    ),
    (0x8000_FFFF, "A failure happened that was not expected."),
    (0x8001_0001, "The callee rejected the call."),
    (0x8001_0002, "The message filter canceled the call."),
    (
        0x8001_0003,
        "The caller is in the middle of dispatching a SendMessage call between tasks, so it cannot call out through PostMessage.",
    ),
    (
        0x8001_0004,
        "The caller is in the middle of dispatching an asynchronous call, so it cannot call out on behalf of that call.",
    ),
    (
        0x8001_0005,
        "Calling out from within a message filter is not allowed.",
    ),
    (
        0x8001_0006,
        "The connection has ended or is in a bad state, and it cannot be used any more. The other connections are still valid.",
    ),
    (
        0x8001_0007,
        "The callee (a server, though not a server application) is unavailable and has vanished. No connection is valid any more, and the call may have been executed.",
    ),
    (
        0x8001_0008,
        "The caller (client) vanished while the callee (server) was handling a call.",
    ),
    (
        0x8001_0009,
        "The data packet that carries the marshaled parameters is wrong.",
    ),
    (
        0x8001_000A,
        "The call was not sent properly because the message queue had no room, and yielding did not empty it.",
    ),
    (
        0x8001_000B,
        "The client (caller) cannot marshal the parameters, for example because there is too little memory.",
    ),
    (
        0x8001_000C,
        "The client (caller) cannot unmarshal the returned data, for example because there is too little memory.",
    ),
    (
        0x8001_000D,
        "The server (callee) cannot marshal the returned data, for example because there is too little memory.",
    ),
    (
        0x8001_000E,
        "The server (callee) cannot unmarshal the parameters, for example because there is too little memory.",
    ),
    (
        0x8001_000F,
        "Received data is not valid. It may be data of the server or of the client.",
    ),
    (
        0x8001_0010,
        "One particular parameter is not valid, so it cannot be marshaled or unmarshaled.",
    ),
    (
        0x8001_0011,
        "One channel in a DDE conversation cannot have two outgoing calls.",
    ),
    (
        0x8001_0012,
        "The callee (a server, though not a server application) is unavailable and has vanished. No connection is valid any more, and the call was not executed.",
    ),
    (0x8001_0100, "A system call did not succeed."),
    (
        0x8001_0101,
        "A required resource, such as memory or events, could not be allocated.",
    ),
    (
        0x8001_0102,
        "Calls were attempted from several threads while in single-threaded mode.",
    ),
    (
        0x8001_0103,
        "The server object has no registration for the interface that was asked for.",
    ),
    (
        0x8001_0104,
        "RPC failed to reach the server with the call, or failed to return what the call gave.",
    ),
    (0x8001_0105, "The server raised an exception."),
    (
        0x8001_0106,
        "The thread mode was already set and cannot be changed any more.",
    ),
    (
        0x8001_0107,
        "The server does not have the method that was called.",
    ),
    (
        0x8001_0108,
        "The called object is no longer connected to its clients.",
    ),
    (
        0x8001_0109,
        "The called object decided not to handle the call at the moment. Try again later.",
    ),
    (
        0x8001_010A,
        "The message filter reported that the application is busy.",
    ),
    (0x8001_010B, "The message filter rejected this call."),
    (
        0x8001_010C,
        "The call control interface was called with data that is not valid.",
    ),
    (
        0x8001_010D,
        "An outgoing call is not possible because the application is busy dispatching an input-synchronous call.",
    ),
    (
        0x8001_010E,
        "This interface was marshaled for a thread other than the one from which the application called it.",
    ),
    (0x8001_010F, "This thread has not called CoInitialize yet."),
    (0x8001_FFFF, "An internal error happened."),
    (0x8002_0001, "This interface is not known."),
    (0x8002_0003, "The member could not be found."),
    (0x8002_0004, "The parameter could not be found."),
    (0x8002_0005, "The types do not match."),
    (0x8002_0006, "The name is not known."),
    (0x8002_0007, "There are no named arguments."),
    (0x8002_0008, "The variable has a bad type."),
    (0x8002_0009, "An exception happened."),
    (0x8002_000A, "The value lies outside the present range."),
    (0x8002_000B, "The index is not valid."),
    (0x8002_000C, "The language is not known."),
    (0x8002_000D, "There is a lock on the memory."),
    (0x8002_000E, "The number of parameters is not valid."),
    (0x8002_000F, "The parameter cannot be left out."),
    (0x8002_0010, "The callee is not valid."),
    (0x8002_0011, "There is no support for collections."),
    (0x8002_8016, "The buffer is not big enough."),
    (
        0x8002_8018,
        "The type library is not valid or has an old format.",
    ),
    (
        0x8002_8019,
        "The type library is not valid or has an old format.",
    ),
    (0x8002_801C, "Access to the OLE registry gave an error."),
    (0x8002_801D, "The library has not been registered."),
    (
        0x8002_8027,
        "A binding was made to a type that is not known.",
    ),
    (0x8002_8028, "A qualified name is not allowed here."),
    (
        0x8002_8029,
        "The forward reference is not valid, or the type referred to has not been compiled.",
    ),
    (0x8002_802A, "The types do not match."),
    (0x8002_802B, "The element could not be found."),
    (0x8002_802C, "The name could mean more than one thing."),
    (0x8002_802D, "The library already has this name."),
    (0x8002_802E, "The LCID is not known."),
    (0x8002_802F, "The given DLL does not define the function."),
    (
        0x8002_88BD,
        "The module is of the wrong kind for this operation.",
    ),
    (0x8002_88C5, "The size can be at most 64K."),
    (
        0x8002_88C6,
        "An ID occurs twice in the inheritance hierarchy.",
    ),
    (
        0x8002_88CF,
        "A standard OLE hmember has the wrong depth of inheritance.",
    ),
    (0x8002_8CA0, "The types do not match."),
    (0x8002_8CA1, "The number of arguments is not valid."),
    (0x8002_8CA2, "An input/output (I/O) error happened."),
    (
        0x8002_8CA3,
        "Creating a temporary file with a unique name gave an error.",
    ),
    (
        0x8002_9C4A,
        "Loading the type library or DLL gave an error.",
    ),
    (
        0x8002_9C83,
        "The property functions do not agree with one another.",
    ),
    (
        0x8002_9C84,
        "Some types or modules depend on each other in a circle.",
    ),
    (0x8003_0001, "The requested operation could not be done."),
    (0x8003_0002, "It was not possible to find %1."),
    (0x8003_0003, "Looking for the path %1 turned up nothing."),
    (
        0x8003_0004,
        "There are too few resources to open one more file.",
    ),
    (
        0x8003_0005,
        "Permission was not given, so access was refused.",
    ),
    (
        0x8003_0006,
        "Something tried to operate on an object that is not valid.",
    ),
    (
        0x8003_0008,
        "There is too little memory to complete the operation.",
    ),
    (
        0x8003_0009,
        "There was an error because the pointer is not valid.",
    ),
    (0x8003_0012, "There are no further entries left to return."),
    (0x8003_0013, "Write protection is on for this disk."),
    (0x8003_0019, "An error happened while seeking."),
    (0x8003_001D, "A disk error happened while writing."),
    (0x8003_001E, "A disk error happened while reading."),
    (0x8003_0020, "A sharing violation happened."),
    (0x8003_0021, "A locking violation happened."),
    (0x8003_0050, "There is already something with the name %1."),
    (
        0x8003_0057,
        "There was an error because a parameter is not valid.",
    ),
    (
        0x8003_0070,
        "The disk has too little free room to complete the operation.",
    ),
    (0x8003_00FA, "An API call ended in an abnormal way."),
    (
        0x8003_00FB,
        "The file %1 does not qualify as a compound file.",
    ),
    (
        0x8003_00FC,
        "%1 cannot be used as a name because it is not valid.",
    ),
    (0x8003_00FD, "An error happened that nobody expected."),
    (
        0x8003_00FE,
        "The requested function has not been implemented.",
    ),
    (
        0x8003_00FF,
        "There was an error because a flag is not valid.",
    ),
    (
        0x8003_0100,
        "The object that something tried to use is busy.",
    ),
    (
        0x8003_0101,
        "The storage was changed after it was last committed.",
    ),
    (
        0x8003_0102,
        "Something tried to use an object that does not exist any longer.",
    ),
    (0x8003_0103, "It is not possible to save."),
    (
        0x8003_0104,
        "The compound file %1 was made by an incompatible version of storage.",
    ),
    (
        0x8003_0105,
        "The compound file %1 was made by a newer version of storage.",
    ),
    (
        0x8003_0106,
        "The operation needs Share.exe or something equivalent to it.",
    ),
    (
        0x8003_0107,
        "An operation that is not allowed was called on storage that is not based on a file.",
    ),
    (
        0x8003_0108,
        "An operation that is not allowed was called on an object that still has marshalings outstanding.",
    ),
    (0x8004_0000, "The OLEVERB structure is not valid."),
    (0x8004_0001, "The advise flags are not valid."),
    (
        0x8004_0002,
        "Enumeration cannot go on because the data that belongs to it is missing.",
    ),
    (0x8004_0003, "This implementation does not accept advises."),
    (0x8004_0004, "This connection ID has no connection."),
    (
        0x8004_0005,
        "The object has to be run before this operation can be done.",
    ),
    (0x8004_0006, "There is no cache on which to operate."),
    (0x8004_0007, "The object has not been initialized."),
    (
        0x8004_0008,
        "The source class of the linked object is a different one now.",
    ),
    (
        0x8004_0009,
        "An attempt to get the object's moniker did not succeed.",
    ),
    (0x8004_000A, "It is not possible to bind to the source."),
    (
        0x8004_000B,
        "The operation is not allowed because the object is static.",
    ),
    (0x8004_000C, "The user canceled the save dialog."),
    (0x8004_000D, "The rectangle is not valid."),
    (
        0x8004_000E,
        "The ole2.dll that was initialized needs a newer compobj.dll than the one present.",
    ),
    (0x8004_000F, "The window handle is not valid."),
    (
        0x8004_0010,
        "None of the in-place active states applies to the object.",
    ),
    (0x8004_0011, "It is not possible to convert the object."),
    (
        0x8004_0012,
        "The operation cannot be done because the object has not been given any storage so far.",
    ),
    (0x8004_0064, "The FORMATETC structure is not valid."),
    (0x8004_0065, "The DVTARGETDEVICE structure is not valid."),
    (0x8004_0066, "The STGMEDIUM structure is not valid."),
    (0x8004_0067, "The STATDATA structure is not valid."),
    (0x8004_0068, "The lindex is not valid."),
    (0x8004_0069, "The tymed is not valid."),
    (0x8004_006A, "The clipboard format is not valid."),
    (0x8004_006B, "One or more aspects are not valid."),
    (
        0x8004_006C,
        "The tdSize parameter in the DVTARGETDEVICE structure is not valid.",
    ),
    (
        0x8004_006D,
        "The object has no support for the IViewObject interface.",
    ),
    (
        0x8004_0100,
        "Something tried revoking a drop target that is not registered.",
    ),
    (
        0x8004_0101,
        "A second registration of this window as a drop target is refused, since the first one is still in effect.",
    ),
    (0x8004_0102, "The window handle is not valid."),
    (
        0x8004_0110,
        "The class has no support for aggregation, or the class object is a remote one.",
    ),
    (
        0x8004_0111,
        "The ClassFactory is unable to supply the requested class.",
    ),
    (0x8004_0140, "Drawing the view gave an error."),
    (0x8004_0150, "Reading the key from the registry failed."),
    (0x8004_0151, "Writing the key to the registry failed."),
    (0x8004_0152, "The key could not be found in the registry."),
    (0x8004_0153, "The value is not valid for the registry."),
    (0x8004_0154, "The class has not been registered."),
    (0x8004_0155, "The interface has not been registered."),
    (0x8004_0170, "The cache was not updated."),
    (0x8004_0180, "The OLE object has no verbs."),
    (0x8004_0181, "The verb is not valid for this OLE object."),
    (0x8004_01A0, "It is not possible to undo at present."),
    (0x8004_01A1, "There is no room available for the tools."),
    (0x8004_01C0, "The Get method of the OLESTREAM failed."),
    (0x8004_01C1, "The Put method of the OLESTREAM failed."),
    (
        0x8004_01C2,
        "The contents of the OLESTREAM have the wrong format.",
    ),
    (
        0x8004_01C3,
        "A call to Windows GDI gave an error while a bitmap was being converted into a DIB.",
    ),
    (
        0x8004_01C4,
        "The contents of the IStorage have the wrong format.",
    ),
    (
        0x8004_01C5,
        "The contents of the IStorage lack a standard stream.",
    ),
    (
        0x8004_01C6,
        "A call to Windows GDI gave an error while a DIB was being converted into a bitmap.",
    ),
    (0x8004_01D0, "The call to OpenClipboard failed."),
    (0x8004_01D1, "The call to EmptyClipboard failed."),
    (0x8004_01D2, "The call to SetClipboard failed."),
    (0x8004_01D3, "The clipboard holds data that is not valid."),
    (0x8004_01D4, "The call to CloseClipboard failed."),
    (0x8004_01E0, "The moniker has to be connected by hand."),
    (0x8004_01E1, "The operation went past its deadline."),
    (0x8004_01E2, "The moniker has to be a generic one."),
    (0x8004_01E3, "The operation is not available."),
    (0x8004_01E4, "The syntax is not valid."),
    (0x8004_01E5, "The moniker has no object."),
    (0x8004_01E6, "The file has a bad extension."),
    (0x8004_01E7, "An intermediate operation failed."),
    (0x8004_01E8, "It is not possible to bind the moniker."),
    (0x8004_01E9, "The moniker has not been bound."),
    (0x8004_01EA, "The moniker is unable to open the file."),
    (
        0x8004_01EB,
        "The operation can succeed only with input from the user.",
    ),
    (
        0x8004_01EC,
        "The class of the moniker does not have an inverse.",
    ),
    (
        0x8004_01ED,
        "The moniker refers to something other than storage.",
    ),
    (0x8004_01EE, "There is no prefix in common."),
    (0x8004_01EF, "Enumerating the moniker failed."),
    (
        0x8004_01F0,
        "CoInitialize has to be called first, and that has not happened yet.",
    ),
    (
        0x8004_01F1,
        "CoInitialize was called earlier, which makes this call a repeat.",
    ),
    (
        0x8004_01F2,
        "There is no way to tell the class of the object.",
    ),
    (0x8004_01F3, "The class string is not valid."),
    (0x8004_01F4, "The interface string is not valid."),
    (0x8004_01F5, "The application could not be found."),
    (
        0x8004_01F6,
        "The application does not allow being run a second time.",
    ),
    (
        0x8004_01F7,
        "There is an error inside the application program.",
    ),
    (0x8004_01F8, "The DLL of the class could not be found."),
    (0x8004_01F9, "There is an error inside the DLL."),
    (
        0x8004_01FA,
        "The application needs another operating system or another version of it.",
    ),
    (0x8004_01FB, "The object has not been registered."),
    (
        0x8004_01FC,
        "Registering this object again is refused, since its first registration is still in effect.",
    ),
    (0x8004_01FD, "The object has no connection to its server."),
    (
        0x8004_01FE,
        "The application was started, but it did not register a class factory.",
    ),
    (0x8004_01FF, "The object was released."),
    (
        0x8008_0001,
        "Something tried to create a class object, without success.",
    ),
    (
        0x8008_0002,
        "The OLE service was unable to bind the object.",
    ),
    (
        0x8008_0003,
        "RPC communication with the OLE service failed.",
    ),
    (0x8008_0004, "The path to the object is bad."),
    (0x8008_0005, "Running the server failed."),
    (
        0x8008_0006,
        "The OLE service was unable to communicate with the server of the object.",
    ),
    (
        0x8008_0007,
        "It was not possible to normalize the path of the moniker.",
    ),
    (
        0x8008_0008,
        "The object server was already stopping when the OLE service contacted it.",
    ),
    (
        0x8008_0009,
        "The pointer given for the root block is not valid.",
    ),
    (
        0x8008_0010,
        "An allocation chain had a link pointer that was not valid.",
    ),
    (
        0x8008_0011,
        "The requested allocation was bigger than possible.",
    ),
];
