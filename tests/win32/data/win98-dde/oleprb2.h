/* What oleprb.c gives to the files it includes. */
#ifndef OLEPRB2_H
#define OLEPRB2_H

static char exe_path[MAX_PATH], exe_folder[MAX_PATH];

/* Starts this program with `args`: its process, or NULL (logged). */
static HANDLE start_self(const char *args);

/* Named auto-reset events. */
static void signal_event(const char *name);
static void reset_event(const char *name);
/* Waits for one, and logs a TIMEOUT with `what` after 10 s. */
static int wait_event(const char *name, const char *what);

#endif
