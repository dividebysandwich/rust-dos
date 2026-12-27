// What Microsoft's JScript gives for dates, for src/win32/shdocvw/script.rs.
// Run it on Windows with:
//
//     cscript //nologo //E:JScript jscript-dates.js
//
// [MS-ES3], 2.1.163, says that getYear in JScript 5.x is the same as
// getFullYear. The engine gives 98 for 1998.
function show(name, value) {
    WScript.Echo(name + " = " + value);
}

function parsed(text) {
    var d = new Date(text);
    show(text, d.getFullYear() + "/" + (d.getMonth() + 1) + "/" + d.getDate() +
        " " + d.getHours() + ":" + d.getMinutes());
}

show("engine", ScriptEngine() + " " + ScriptEngineMajorVersion() + "." +
    ScriptEngineMinorVersion());
show("getYear in 1899", new Date(1899, 5, 1).getYear());
show("getYear in 1900", new Date(1900, 5, 1).getYear());
show("getYear in 1998", new Date(1998, 5, 1).getYear());
show("getYear in 1999", new Date(1999, 11, 31).getYear());
show("getYear in 2001", new Date(2001, 5, 1).getYear());
show("getFullYear of year 98", new Date(98, 0, 1).getFullYear());
show("getDate of day 0 of March 2001", new Date(2001, 2, 0).getDate());
parsed("December 24, 2001 18:30:00");
parsed("24 Dec 2001");
parsed("12/24/2001 6:30 PM");
parsed("12/24/98");
parsed("12-24-2001");
parsed("2001/12/24");
parsed("2001-12-24");
parsed("bad");
