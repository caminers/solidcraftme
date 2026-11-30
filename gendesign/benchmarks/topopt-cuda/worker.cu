// Optional, out-of-process CUDA research worker. MIT OR Apache-2.0.
// Uses only NVIDIA's installed CUDA/cuBLAS SDK; never linked into the Rust app.
#include <cuda_runtime.h>
#include <cublas_v2.h>
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <limits>
#include <memory>
#include <sstream>
#if defined(__linux__)
#include <poll.h>
#include <unistd.h>
#endif
#include <stdexcept>
#include <string>
#include <vector>

using Clock = std::chrono::steady_clock;
static double seconds(Clock::time_point t) { return std::chrono::duration<double>(Clock::now()-t).count(); }
static void require(bool b, const char* message) { if (!b) throw std::runtime_error(message); }
static void cuda_check(cudaError_t e) { if (e != cudaSuccess) throw std::runtime_error(cudaGetErrorString(e)); }
static void blas_check(cublasStatus_t s) { require(s == CUBLAS_STATUS_SUCCESS, "CUBLAS_ERROR"); }
static void launch_check() { cuda_check(cudaGetLastError()); }
template<class T> struct Device {
    T* p = nullptr;
    size_t count;
    explicit Device(size_t n): count(n) { cuda_check(cudaMalloc(reinterpret_cast<void**>(&p),n*sizeof(T))); }
    ~Device() { if (p) cudaFree(p); }
    Device(const Device&) = delete;
    Device& operator=(const Device&) = delete;
    void put(const std::vector<T>& v) { require(v.size()==count,"DEVICE_SIZE"); cuda_check(cudaMemcpy(p,v.data(),count*sizeof(T),cudaMemcpyHostToDevice)); }
    std::vector<T> get() const { std::vector<T> v(count); cuda_check(cudaMemcpy(v.data(),p,count*sizeof(T),cudaMemcpyDeviceToHost)); return v; }
};
struct Blas {
    cublasHandle_t h = nullptr;
    Blas() { blas_check(cublasCreate(&h)); blas_check(cublasSetAtomicsMode(h,CUBLAS_ATOMICS_NOT_ALLOWED)); blas_check(cublasSetMathMode(h,CUBLAS_DEFAULT_MATH)); }
    ~Blas() { if(h) cublasDestroy(h); }
    double dot(int n,const double* a,const double* b) const { double r=0; blas_check(cublasDdot(h,n,a,1,b,1,&r)); require(std::isfinite(r),"DOT_NONFINITE"); return r; }
};
__constant__ double stiffness[576];
__constant__ int cx[8] = {0,1,1,0,0,1,1,0};
__constant__ int cy[8] = {0,0,1,1,0,0,1,1};
__constant__ int cz[8] = {0,0,0,0,1,1,1,1};
__device__ int corner(int x,int y,int z) { return 4*z+(y ? (x ? 2:3) : x); }

// One writer per node, fixed incident-element order; no floating-point atomics.
__global__ void apply(int nx,int ny,int nz,const double* scale,const unsigned char* fixed,const double* u,double* y) {
    int n=blockIdx.x*blockDim.x+threadIdx.x;
    int sx=nx+1,sy=ny+1,nodes=sx*sy*(nz+1); if(n>=nodes)return;
    if(fixed[3*n] && fixed[3*n+1] && fixed[3*n+2]) { for(int d=0;d<3;d++) y[3*n+d]=u[3*n+d]; return; }
    int i=n%sx,j=(n/sx)%sy,k=n/(sx*sy);
    double acc[3]={0,0,0};
    for(int dz=0;dz<2;dz++) for(int dy=0;dy<2;dy++) for(int dx=0;dx<2;dx++) {
        int ex=i-dx,ey=j-dy,ez=k-dz;
        if(ex<0 || ey<0 || ez<0 || ex>=nx || ey>=ny || ez>=nz)continue;
        int e=ex+nx*(ey+ny*ez),a=corner(dx,dy,dz),base=ex+sx*(ey+sy*ez);
        double t[3]={0,0,0};
        for(int b=0;b<8;b++) {
            int m=3*(base+cx[b]+sx*(cy[b]+sy*cz[b]));
            double u0=u[m],u1=u[m+1],u2=u[m+2];
            for(int d=0;d<3;d++) { int row=(3*a+d)*24+3*b; t[d]+=stiffness[row]*u0+stiffness[row+1]*u1+stiffness[row+2]*u2; }
        }
        for(int d=0;d<3;d++)acc[d]+=scale[e]*t[d];
    }
    for(int d=0;d<3;d++)y[3*n+d]=fixed[3*n+d] ? u[3*n+d] : acc[d];
}
__global__ void diagonal(int nx,int ny,int nz,const double* scale,const unsigned char* fixed,double* inverse,int* failed) {
    int n=blockIdx.x*blockDim.x+threadIdx.x,sx=nx+1,sy=ny+1; if(n>=sx*sy*(nz+1))return;
    int i=n%sx,j=(n/sx)%sy,k=n/(sx*sy); double a[3][3]={{0,0,0},{0,0,0},{0,0,0}};
    for(int dz=0;dz<2;dz++)for(int dy=0;dy<2;dy++)for(int dx=0;dx<2;dx++) {
        int ex=i-dx,ey=j-dy,ez=k-dz;
        if(ex<0||ey<0||ez<0||ex>=nx||ey>=ny||ez>=nz)continue;
        int e=ex+nx*(ey+ny*ez),local=corner(dx,dy,dz);
        for(int r=0;r<3;r++)for(int c=0;c<3;c++)a[r][c]+=scale[e]*stiffness[(3*local+r)*24+3*local+c];
    }
    for(int d=0;d<3;d++)if(fixed[3*n+d]) { for(int q=0;q<3;q++){a[d][q]=0;a[q][d]=0;}a[d][d]=1; }
    double det=a[0][0]*(a[1][1]*a[2][2]-a[1][2]*a[2][1])-a[0][1]*(a[1][0]*a[2][2]-a[1][2]*a[2][0])+a[0][2]*(a[1][0]*a[2][1]-a[1][1]*a[2][0]);
    if(!isfinite(det)||det<=0){atomicExch(failed,1);return;}
    double* v=inverse+9*n;
    v[0]=(a[1][1]*a[2][2]-a[1][2]*a[2][1])/det;v[1]=(a[0][2]*a[2][1]-a[0][1]*a[2][2])/det;v[2]=(a[0][1]*a[1][2]-a[0][2]*a[1][1])/det;
    v[3]=(a[1][2]*a[2][0]-a[1][0]*a[2][2])/det;v[4]=(a[0][0]*a[2][2]-a[0][2]*a[2][0])/det;v[5]=(a[0][2]*a[1][0]-a[0][0]*a[1][2])/det;
    v[6]=(a[1][0]*a[2][1]-a[1][1]*a[2][0])/det;v[7]=(a[0][1]*a[2][0]-a[0][0]*a[2][1])/det;v[8]=(a[0][0]*a[1][1]-a[0][1]*a[1][0])/det;
}
__global__ void energies(int nx,int ny,int nz,const double* u,double* out) {
    int e=blockIdx.x*blockDim.x+threadIdx.x;if(e>=nx*ny*nz)return;
    int sx=nx+1,sy=ny+1,i=e%nx,j=(e/nx)%ny,k=e/(nx*ny),base=i+sx*(j+sy*k);
    double ue[24];for(int b=0;b<8;b++)for(int d=0;d<3;d++)ue[3*b+d]=u[3*(base+cx[b]+sx*(cy[b]+sy*cz[b]))+d];
    double sum=0;for(int r=0;r<24;r++){double kr=0;for(int b=0;b<24;b++)kr+=stiffness[24*r+b]*ue[b];sum+=ue[r]*kr;}out[e]=sum;
}
__global__ void precondition(int nodes,const double* inv,const double* r,double* z) {
    int n=blockIdx.x*blockDim.x+threadIdx.x;if(n>=nodes)return;
    for(int d=0;d<3;d++)z[3*n+d]=inv[9*n+3*d]*r[3*n]+inv[9*n+3*d+1]*r[3*n+1]+inv[9*n+3*d+2]*r[3*n+2];
}
__global__ void residual(int n,const unsigned char* fixed,const double* b,const double* kx,double* r) {
    int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)r[i]=fixed[i]?0:b[i]-kx[i];
}
__global__ void update(int n,double alpha,double* x,double* r,const double* p,const double* q) {
    int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n){x[i]+=alpha*p[i];r[i]-=alpha*q[i];}
}
__global__ void direction(int n,double beta,const double* z,double* p) {
    int i=blockIdx.x*blockDim.x+threadIdx.x;if(i<n)p[i]=z[i]+beta*p[i];
}

struct Input {
    int nx,ny,nz,nodes,cells,dofs,cases,max_it;
    double rtol;
    std::vector<double> ke,scale,probe;
    std::vector<unsigned char> fixed;
    std::vector<std::vector<double>> rhs,initial;
};
static uint64_t read_u64(std::istream& f) { unsigned char b[8];f.read(reinterpret_cast<char*>(b),8);require(bool(f),"TRUNCATED_INPUT");uint64_t x=0;for(int i=0;i<8;i++)x|=uint64_t(b[i])<<(8*i);return x; }
static double read_double(std::istream& f) { uint64_t u=read_u64(f);double d;static_assert(sizeof(d)==8);std::memcpy(&d,&u,8);require(std::isfinite(d),"NONFINITE_INPUT");return d; }
static std::vector<double> read_vector(std::istream& f,size_t n) { std::vector<double> v(n);for(double& x:v)x=read_double(f);return v; }
static Input read_input(const char* path) {
    std::ifstream f(path,std::ios::binary);require(bool(f),"INPUT_OPEN");
    char magic[8];f.read(magic,8);require(bool(f)&&std::memcmp(magic,"GDCUI001",8)==0,"INPUT_VERSION");
    uint64_t nx=read_u64(f),ny=read_u64(f),nz=read_u64(f),cases=read_u64(f),max_it=read_u64(f);
    require(nx>0&&ny>0&&nz>0&&nx<=128&&ny<=128&&nz<=128,"GRID_LIMITS");
    uint64_t cells=nx*ny*nz,nodes=(nx+1)*(ny+1)*(nz+1);
    require(cells<=1000000&&nodes<=2000000&&cases>0&&cases<=8&&max_it>0&&max_it<=100000,"INPUT_LIMITS");
    Input in{int(nx),int(ny),int(nz),int(nodes),int(cells),int(3*nodes),int(cases),int(max_it),read_double(f),{},{},{},{},{},{}};
    require(in.rtol>=1e-12&&in.rtol<=1e-2,"TOLERANCE_LIMITS");
    in.ke=read_vector(f,576);for(int i=0;i<24;i++)for(int j=0;j<24;j++)require(in.ke[24*i+j]==in.ke[24*j+i],"STIFFNESS_NOT_SYMMETRIC");
    in.scale=read_vector(f,cells);for(double s:in.scale)require(s>0&&s<=1,"SCALE_LIMITS");
    in.fixed.resize(in.dofs);f.read(reinterpret_cast<char*>(in.fixed.data()),in.dofs);require(bool(f),"TRUNCATED_MASK");for(auto b:in.fixed)require(b<=1,"MASK_VALUE");
    in.probe=read_vector(f,in.dofs);
    for(int c=0;c<in.cases;c++) {
        in.rhs.push_back(read_vector(f,in.dofs));in.initial.push_back(read_vector(f,in.dofs));
        for(int i=0;i<in.dofs;i++)if(in.fixed[i])require(in.rhs.back()[i]==0&&in.initial.back()[i]==0,"FIXED_DOF_NONZERO");
    }
    require(f.peek()==std::char_traits<char>::eof(),"TRAILING_INPUT");return in;
}
static void write_vector(const std::filesystem::path& path,const std::vector<double>& values) {
    std::ofstream f(path,std::ios::binary);require(bool(f),"OUTPUT_OPEN");
    for(double x:values){require(std::isfinite(x),"OUTPUT_NONFINITE");uint64_t u;std::memcpy(&u,&x,8);char b[8];for(int i=0;i<8;i++)b[i]=char((u>>(8*i))&255);f.write(b,8);}require(bool(f),"OUTPUT_WRITE");
}
static std::string quote(const std::string& s) { std::string r="\"";for(unsigned char c:s){if(c=='"'||c=='\\'){r+='\\';r+=char(c);}else if(c<32)throw std::runtime_error("METADATA_CONTROL_CHAR");else r+=char(c);}return r+'"'; }


// Stable execution identity, bound by the Rust adapter together with this binary's hash.
static std::string identity(const cudaDeviceProp& prop,const Blas& blas) {
    int driver=0,runtime=0,version=0;
    cuda_check(cudaDriverGetVersion(&driver));cuda_check(cudaRuntimeGetVersion(&runtime));blas_check(cublasGetVersion(blas.h,&version));
    std::ostringstream uuid;uuid<<std::hex<<std::setfill('0');for(unsigned char c:prop.uuid.bytes)uuid<<std::setw(2)<<unsigned(c);
    return "{\"protocol_version\":1,\"precision\":\"fp64\",\"device\":"+quote(prop.name)+",\"device_uuid\":"+quote(uuid.str())+
        ",\"compute_capability\":"+quote(std::to_string(prop.major)+"."+std::to_string(prop.minor))+",\"driver_version\":"+std::to_string(driver)+
        ",\"runtime_version\":"+std::to_string(runtime)+",\"cublas_version\":"+std::to_string(version)+"}";
}

// The parent keeps stdin open while a request is in flight. A closed pipe cancels
// computation, including when the parent exits unexpectedly. No signal handler or
// CUDA API is run from a signal context.
static void require_parent() {
#if defined(__linux__)
    pollfd fd{STDIN_FILENO, POLLHUP, 0};
    int ready=poll(&fd,1,0);
    require(ready>=0,"PARENT_PIPE_POLL");
    require(!(fd.revents&(POLLHUP|POLLERR|POLLNVAL)),"PARENT_DISCONNECTED");
#else
    throw std::runtime_error("PERSISTENT_REQUIRES_LINUX");
#endif
}

struct Session {
    int nx,ny,nz,nodes,cells,dofs;
    std::vector<double> ke;
    std::vector<unsigned char> mask;
    cudaDeviceProp prop;
    size_t requested;
    double setup_seconds=0;
    Device<double> scale,inverse,x,b,r,z,p,q,probe,ep;
    Device<unsigned char> fixed;
    Device<int> failed;
    Blas blas;
    Session(const Input& in,cudaDeviceProp device,size_t bytes):
        nx(in.nx),ny(in.ny),nz(in.nz),nodes(in.nodes),cells(in.cells),dofs(in.dofs),
        ke(in.ke),mask(in.fixed),prop(device),requested(bytes),
        scale(cells),inverse(size_t(nodes)*9),x(dofs),b(dofs),r(dofs),z(dofs),p(dofs),q(dofs),probe(dofs),ep(cells),fixed(dofs),failed(1) {
        fixed.put(mask);
        cuda_check(cudaMemcpyToSymbol(stiffness,ke.data(),576*sizeof(double)));
        cuda_check(cudaDeviceSynchronize());
    }
    void same_system(const Input& in) const {
        require(in.nx==nx&&in.ny==ny&&in.nz==nz,"SESSION_GRID_CHANGED");
        require(in.fixed==mask,"SESSION_SUPPORTS_CHANGED");
        require(in.ke.size()==ke.size()&&std::memcmp(in.ke.data(),ke.data(),ke.size()*sizeof(double))==0,"SESSION_STIFFNESS_CHANGED");
    }
    void solve(const Input& in,const std::filesystem::path& out,double parse_s,bool persistent,uint64_t request) {
        same_system(in);
        require(std::filesystem::create_directory(out),"DESTINATION_EXISTS");
        if(persistent) std::cout<<"{\"op\":\"started\",\"request\":"<<request<<"}"<<std::endl;
        auto start=Clock::now();
        scale.put(in.scale);probe.put(in.probe);cuda_check(cudaMemset(failed.p,0,sizeof(int)));
        cuda_check(cudaDeviceSynchronize());double transfer_s=seconds(start);
        double setup_s=transfer_s+((!persistent||request==1)?setup_seconds:0);
        int node_blocks=(nodes+127)/128,dof_blocks=(dofs+255)/256,cell_blocks=(cells+127)/128;
        start=Clock::now();diagonal<<<node_blocks,128>>>(nx,ny,nz,scale.p,fixed.p,inverse.p,failed.p);launch_check();cuda_check(cudaDeviceSynchronize());require(failed.get()[0]==0,"SINGULAR_BLOCK");double update_s=seconds(start);
        start=Clock::now();apply<<<node_blocks,128>>>(nx,ny,nz,scale.p,fixed.p,probe.p,q.p);launch_check();energies<<<cell_blocks,128>>>(nx,ny,nz,probe.p,ep.p);launch_check();cuda_check(cudaDeviceSynchronize());double probe_s=seconds(start);
        write_vector(out/"operator.bin",q.get());write_vector(out/"energies.bin",ep.get());write_vector(out/"inverse.bin",inverse.get());
        std::ofstream stats(out/"stats.json");require(bool(stats),"STATS_OPEN");
        stats<<std::setprecision(17)<<"{\"schema_version\":1,\"backend\":\"cuda-fp64-block-jacobi-research\",\"device\":"<<quote(prop.name)
            <<",\"compute_capability\":"<<quote(std::to_string(prop.major)+"."+std::to_string(prop.minor))
            <<",\"identity\":"<<identity(prop,blas)<<",\"persistent\":"<<(persistent?"true":"false")<<",\"request_index\":"<<request
            <<",\"context_reused\":"<<((persistent&&request>1)?"true":"false")<<",\"context_setup_seconds\":"<<setup_seconds
            <<",\"parse_seconds\":"<<parse_s<<",\"setup_transfer_seconds\":"<<setup_s<<",\"request_transfer_seconds\":"<<transfer_s
            <<",\"update_seconds\":"<<update_s<<",\"probe_seconds\":"<<probe_s<<",\"device_allocation_bytes\":"<<requested<<",\"cases\":[";
        for(int c=0;c<in.cases;c++) {
            if(persistent) require_parent();
            x.put(in.initial[c]);b.put(in.rhs[c]);cuda_check(cudaDeviceSynchronize());start=Clock::now();
            double norm=std::sqrt(blas.dot(in.dofs,b.p,b.p));int it=0,pass=0;double rel=0;
            auto true_residual=[&]() { apply<<<node_blocks,128>>>(in.nx,in.ny,in.nz,scale.p,fixed.p,x.p,q.p);launch_check();residual<<<dof_blocks,256>>>(in.dofs,fixed.p,b.p,q.p,r.p);launch_check();return std::sqrt(blas.dot(in.dofs,r.p,r.p))/norm; };
            if(norm==0)cuda_check(cudaMemset(x.p,0,size_t(in.dofs)*sizeof(double)));
            else {
                rel=true_residual();
                while(rel>in.rtol && it<in.max_it) {
                    double pass_start=rel,target=pass==0 ? in.rtol : std::min(in.rtol,0.5*pass_start);
                    precondition<<<node_blocks,128>>>(in.nodes,inverse.p,r.p,z.p);launch_check();double rz=blas.dot(in.dofs,r.p,z.p);require(rz>0,"PCG_PRECONDITIONER_BREAKDOWN");cuda_check(cudaMemcpy(p.p,z.p,size_t(in.dofs)*sizeof(double),cudaMemcpyDeviceToDevice));double rec=rel;
                    while(rec>target && it<in.max_it) {
                        if(persistent) require_parent();
                        apply<<<node_blocks,128>>>(in.nx,in.ny,in.nz,scale.p,fixed.p,p.p,q.p);launch_check();double pq=blas.dot(in.dofs,p.p,q.p);require(pq>0,"PCG_BREAKDOWN");double alpha=rz/pq;require(std::isfinite(alpha),"PCG_ALPHA_NONFINITE");
                        update<<<dof_blocks,256>>>(in.dofs,alpha,x.p,r.p,p.p,q.p);launch_check();++it;
                        if(persistent && c==0 && it==1) std::cout<<"{\"op\":\"solving\",\"request\":"<<request<<",\"case\":0}"<<std::endl;
                        rec=std::sqrt(blas.dot(in.dofs,r.p,r.p))/norm;
                        if(rec<=target)break;
                        precondition<<<node_blocks,128>>>(in.nodes,inverse.p,r.p,z.p);launch_check();double rz_new=blas.dot(in.dofs,r.p,z.p);require(rz_new>0,"PCG_PRECONDITIONER_BREAKDOWN");double beta=rz_new/rz;require(std::isfinite(beta),"PCG_BETA_NONFINITE");rz=rz_new;direction<<<dof_blocks,256>>>(in.dofs,beta,z.p,p.p);launch_check();
                    }
                    rel=true_residual();if(pass>0&&rel>in.rtol&&rel>0.5*pass_start)break;++pass;
                }
            }
            cuda_check(cudaDeviceSynchronize());double solve_s=seconds(start),compliance=blas.dot(in.dofs,b.p,x.p);
            bool converged=rel<=in.rtol;require(converged,"PCG_NOT_CONVERGED");
            write_vector(out/("solution-"+std::to_string(c)+".bin"),x.get());
            energies<<<cell_blocks,128>>>(in.nx,in.ny,in.nz,x.p,ep.p);launch_check();
            write_vector(out/("solution-energies-"+std::to_string(c)+".bin"),ep.get());
            if(c)stats<<",";stats<<"{\"iterations\":"<<it<<",\"true_relative_residual\":"<<rel<<",\"converged\":true,\"compliance\":"<<compliance<<",\"solve_seconds\":"<<solve_s<<"}";
        }

        if(persistent) require_parent();
        stats<<"],\"analysis_admitted\":false}\n";require(bool(stats),"STATS_WRITE");stats.close();require(bool(stats),"STATS_CLOSE");
    }
};

static std::unique_ptr<Session> setup_session(const Input& in) {
    auto start=Clock::now();int count=0;cuda_check(cudaGetDeviceCount(&count));require(count>0,"CUDA_UNAVAILABLE");
    cudaDeviceProp prop{};cuda_check(cudaGetDeviceProperties(&prop,0));cuda_check(cudaSetDevice(0));
    size_t free_bytes=0,total_bytes=0;cuda_check(cudaMemGetInfo(&free_bytes,&total_bytes));
    size_t requested=sizeof(double)*(size_t(in.cells)*2+size_t(in.nodes)*9+size_t(in.dofs)*8)+in.dofs+sizeof(int);
    require(requested<free_bytes*3/4,"CUDA_MEMORY_BUDGET");
    auto session=std::make_unique<Session>(in,prop,requested);session->setup_seconds=seconds(start);return session;
}

// Bounded, line-framed commands. Hex paths support spaces and UTF-8 without an
// extra JSON dependency. The worker chooses result names; callers cannot reuse a
// result directory or redirect a request's writes outside its session.
static bool command_line(std::string& line) {
    line.clear();char c;
    while(std::cin.get(c)) {
        if(c=='\n')return true;
        require(line.size()<8200,"COMMAND_LIMIT");line.push_back(c);
    }
    require(line.empty(),"TRUNCATED_COMMAND");return false;
}
static std::string input_path(const std::string& command) {
    require(command.rfind("SOLVE ",0)==0,"COMMAND_INVALID");
    auto hex=command.substr(6);require(!hex.empty()&&hex.size()%2==0&&hex.size()<=8192,"COMMAND_PATH_LIMIT");
    auto digit=[](char c)->int {if(c>='0'&&c<='9')return c-'0';if(c>='a'&&c<='f')return c-'a'+10;if(c>='A'&&c<='F')return c-'A'+10;throw std::runtime_error("COMMAND_PATH_HEX");};
    std::string path;path.reserve(hex.size()/2);
    for(size_t i=0;i<hex.size();i+=2) {unsigned char c=16*digit(hex[i])+digit(hex[i+1]);require(c>=32&&c!=127,"COMMAND_PATH_CONTROL");path.push_back(char(c));}
    return path;
}

int main(int argc,char** argv) {
    try {
        if(argc==2&&std::string(argv[1])=="--identity") {
            int count=0;cuda_check(cudaGetDeviceCount(&count));require(count>0,"CUDA_UNAVAILABLE");cuda_check(cudaSetDevice(0));
            cudaDeviceProp prop{};cuda_check(cudaGetDeviceProperties(&prop,0));Blas blas;
            std::cout<<identity(prop,blas)<<std::endl;return 0;
        }
        if(argc==4&&std::string(argv[1])=="--persistent") {
#if !defined(__linux__)
            throw std::runtime_error("PERSISTENT_REQUIRES_LINUX");
#endif
            std::filesystem::path root(argv[3]);
            // The initial input fixes grid/KE0/supports; RHS, initial guesses,
            // tolerance, iteration budget, probe and density scales may change.
            auto session=[&]() {Input in=read_input(argv[2]);require(std::filesystem::create_directory(root),"DESTINATION_EXISTS");return setup_session(in);}();
            std::cout<<"{\"op\":\"ready\",\"protocol_version\":1,\"device\":"<<quote(session->prop.name)<<",\"device_allocation_bytes\":"<<session->requested<<",\"context_setup_seconds\":"<<std::setprecision(17)<<session->setup_seconds<<",\"identity\":"<<identity(session->prop,session->blas)<<"}"<<std::endl;
            std::string command;uint64_t request=0;
            while(command_line(command)) {
                if(command=="QUIT") {std::cout<<"{\"op\":\"closed\",\"reason\":\"quit\"}"<<std::endl;return 0;}
                require(request<10000,"SESSION_REQUEST_LIMIT");
                auto path=input_path(command);auto start=Clock::now();Input in=read_input(path.c_str());double parse_s=seconds(start);
                auto name="solve-"+std::to_string(++request);
                session->solve(in,root/name,parse_s,true,request);
                std::cout<<"{\"op\":\"done\",\"request\":"<<request<<",\"output\":"<<quote(name)<<"}"<<std::endl;
            }
            std::cout<<"{\"op\":\"closed\",\"reason\":\"eof\"}"<<std::endl;return 0;
        }
        require(argc==3,"usage: worker INPUT_BIN NEW_OUTPUT_DIR | worker --persistent INPUT_BIN NEW_SESSION_DIR");
        auto start=Clock::now();Input in=read_input(argv[1]);double parse_s=seconds(start);
        // Refuse existing paths before initializing CUDA, as the one-shot worker did.
        require(!std::filesystem::exists(argv[2]),"DESTINATION_EXISTS");
        auto session=setup_session(in);session->solve(in,argv[2],parse_s,false,0);return 0;
    } catch(const std::exception& e) {std::cerr<<"CUDA_RESEARCH_WORKER_FAILED: "<<e.what()<<"\n";return 1;}
}
