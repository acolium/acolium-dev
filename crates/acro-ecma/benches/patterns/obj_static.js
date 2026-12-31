(()=>{ class C{static n=0; static inc(){return ++C.n}} for(let i=0;i<200000;i++) C.inc(); return C.n; })()
