(()=>{ const r=/(\d+)-(\w+)/g, s='12-ab 34-cd 56-ef 78-gh'; let n=0; for(let i=0;i<10000;i++){let m; while((m=r.exec(s))) n+=+m[1]} return n; })()
