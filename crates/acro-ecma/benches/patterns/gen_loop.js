(()=>{ function* g(k){for(let i=0;i<k;i++) yield i} let n=0; for(let i=0;i<3000;i++) for(const x of g(50)) n+=x; return n; })()
