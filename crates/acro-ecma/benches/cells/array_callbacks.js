function run(){const a=Array.from({length:1000},(_,i)=>i);let s=0;for(let i=0;i<60;i++)s+=a.map(x=>x*2).filter(x=>x%3===0).reduce((p,q)=>p+q,0);return s;}run()
