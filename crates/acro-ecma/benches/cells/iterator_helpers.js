function*g(n){for(let i=0;i<n;i++)yield i;}function run(){let s=0;for(let k=0;k<20;k++)s+=g(1000).map(x=>x*2).filter(x=>x%3===0).take(200).reduce((p,q)=>p+q,0);return s;}run()
