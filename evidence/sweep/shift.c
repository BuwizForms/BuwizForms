// Moves the wall clock of one program by SHIFT seconds; the monotonic clock and the times of files stay real.
// gcc -shared -fPIC -O2 -o shift.so shift.c -ldl
#define _GNU_SOURCE
#include <dlfcn.h>
#include <pthread.h>
#include <semaphore.h>
#include <stdlib.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>
static long off(void) { static long v; static int got; if (!got) { const char *s = getenv("SHIFT"); v = s ? atol(s) : 0; got = 1; } return v; }
static int real_clock(clockid_t id, struct timespec *t) { return (int)syscall(SYS_clock_gettime, id, t); }
int clock_gettime(clockid_t id, struct timespec *t) { int r = real_clock(id, t); if (r == 0 && (id == CLOCK_REALTIME || id == CLOCK_REALTIME_COARSE)) t->tv_sec += off(); return r; }
int gettimeofday(struct timeval *tv, void *tz) { struct timespec t; (void)tz; clock_gettime(CLOCK_REALTIME, &t); if (tv) { tv->tv_sec = t.tv_sec; tv->tv_usec = t.tv_nsec / 1000; } return 0; }
time_t time(time_t *out) { struct timespec t; clock_gettime(CLOCK_REALTIME, &t); if (out) *out = t.tv_sec; return t.tv_sec; }
int timespec_get(struct timespec *t, int base) { if (base != TIME_UTC) return 0; clock_gettime(CLOCK_REALTIME, t); return base; }
// A wait until a wall-clock moment: the kernel counts on the real clock, so the moment is moved back.
static const struct timespec *back(const struct timespec *at, struct timespec *b) { struct timespec n; *b = *at; real_clock(CLOCK_REALTIME, &n); long d = at->tv_sec - n.tv_sec, o = off(); if (o > 0 ? d > o / 2 : (o < 0 && d < o / 2 && at->tv_sec > 1000000000)) b->tv_sec -= o; return b; }
int pthread_cond_timedwait(pthread_cond_t *c, pthread_mutex_t *m, const struct timespec *at) { static int (*f)(pthread_cond_t *, pthread_mutex_t *, const struct timespec *); struct timespec b; if (!f) f = dlvsym(RTLD_NEXT, "pthread_cond_timedwait", "GLIBC_2.3.2"); return f(c, m, back(at, &b)); }
int sem_timedwait(sem_t *s, const struct timespec *at) { static int (*f)(sem_t *, const struct timespec *); struct timespec b; if (!f) f = dlsym(RTLD_NEXT, "sem_timedwait"); return f(s, back(at, &b)); }
