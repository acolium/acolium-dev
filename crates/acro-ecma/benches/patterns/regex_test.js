(()=>{ const r=/^[\w.]+@[\w.]+\.\w+$/; const a=['a.b@c.de','nope','x@y.z','@@']; let n=0; for(let i=0;i<80000;i++) if(r.test(a[i&3])) n++; return n; })()
