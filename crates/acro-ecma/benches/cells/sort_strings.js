function run(){const a=[];let x=1;for(let i=0;i<12000;i++){x=(x*1103515245+12345)%2147483648;a.push('s'+x);}a.sort();return a[0]+a[6000];}run()
