(()=>{ let n=0; let p=Promise.resolve(0); for(let i=0;i<20000;i++) p=p.then(v=>{n=v;return v+1}); return n; })()
