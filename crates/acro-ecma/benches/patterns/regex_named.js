(()=>{ const r=/(?<y>\d{4})-(?<m>\d\d)/; let n=0; for(let i=0;i<30000;i++){const {y,m}='on 2024-05'.match(r).groups; n+=+y+ +m} return n; })()
