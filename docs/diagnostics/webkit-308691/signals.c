// Preloaded into WPEWebProcess: sends a harmless signal to each worker thread, again and again.
//   gcc -shared -fPIC -O2 -o signals.so signals.c
// SIGNAL_EVERY_US=50  how often (0: only count WebKit's own)
// SIGNAL_ALTSTACK=1   the handler runs on a stack of its own, so the thread's stack is not written to
#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

static int every, separate, on, number;
static atomic_long sent, handled, own;

static void nothing(int s) { (void)s; atomic_fetch_add(&handled, 1); }

struct start { void *(*run)(void *); void *with; };
static void *started(void *p) {
  struct start s = *(struct start *)p;
  free(p);
  stack_t stack = { .ss_sp = malloc(1 << 17), .ss_size = 1 << 17 };
  sigaltstack(&stack, NULL);
  return s.run(s.with);
}
int pthread_create(pthread_t *t, const pthread_attr_t *a, void *(*run)(void *), void *with) {
  static int (*real)(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
  if (!real) real = dlsym(RTLD_NEXT, "pthread_create");
  if (!on || !separate) return real(t, a, run, with);
  struct start *s = malloc(sizeof *s);
  *s = (struct start){ run, with };
  return real(t, a, started, s);
}

// WebKit pauses a thread with pthread_kill: count those sent to a worker.
int pthread_kill(pthread_t t, int s) {
  static int (*real)(pthread_t, int);
  if (!real) real = dlsym(RTLD_NEXT, "pthread_kill");
  char name[16] = "";
  if (on && s && !pthread_getname_np(t, name, sizeof name) && !strcmp(name, "WebCore: Worker")) atomic_fetch_add(&own, 1);
  return real(t, s);
}

static void *send(void *unused) {
  (void)unused;
  int ids[64], n = 0;
  for (long round = 0;; round++) {
    if (round % 100 == 0) {
      n = 0;
      DIR *d = opendir("/proc/self/task");
      for (struct dirent *e; d && (e = readdir(d));) {
        char path[64], name[32] = "";
        snprintf(path, sizeof path, "/proc/self/task/%.20s/comm", e->d_name);
        FILE *f = fopen(path, "r");
        if (f) { if (fgets(name, sizeof name, f) && !strncmp(name, "WebCore: Worker", 15) && n < 64) ids[n++] = atoi(e->d_name); fclose(f); }
      }
      if (d) closedir(d);
      const char *dir = getenv("SIGNAL_LOG");
      if (dir) {
        char path[256];
        snprintf(path, sizeof path, "%s/%d", dir, getpid());
        FILE *f = fopen(path, "w");
        if (f) { fprintf(f, "%ld %ld %ld\n", sent, handled, own); fclose(f); }
      }
    }
    for (int i = 0; every && i < n; i++) if (!syscall(SYS_tgkill, getpid(), ids[i], number)) atomic_fetch_add(&sent, 1);
    usleep(every ? every : 1000);
  }
  return NULL;
}

__attribute__((constructor)) static void begin(void) {
  char name[32] = "";
  FILE *f = fopen("/proc/self/comm", "r");
  if (f) { if (!fgets(name, sizeof name, f)) name[0] = 0; fclose(f); }
  if (strncmp(name, "WPEWebProcess", 13)) return;
  every = atoi(getenv("SIGNAL_EVERY_US") ?: "50");
  separate = atoi(getenv("SIGNAL_ALTSTACK") ?: "0");
  number = SIGRTMIN + 9;
  struct sigaction a = { .sa_handler = nothing, .sa_flags = SA_RESTART | (separate ? SA_ONSTACK : 0) };
  sigaction(number, &a, NULL);
  int kept = separate; separate = 0; on = 1;
  pthread_t t;
  pthread_create(&t, NULL, send, NULL);
  separate = kept;
}
