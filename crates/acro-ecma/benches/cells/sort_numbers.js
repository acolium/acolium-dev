function run(){const a=[];let x=1;for(let i=0;i<40000;i++){x=(x*1103515245+12345)%2147483648;a.push(x);}a.sort((p,q)=>p-q);return a[0]+a[20000];}run()
