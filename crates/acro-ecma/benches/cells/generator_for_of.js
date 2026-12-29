function*g(n){for(let i=0;i<n;i++)yield i;}function run(){let s=0;for(let k=0;k<100;k++)for(const v of g(1000))s+=v;return s;}run()
